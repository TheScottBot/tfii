// The native search panel (section 13): a non activating NSPanel that takes
// typing at once above the current desktop context, drawn from the theme's
// tokens through PanelStyleSheet, and driven entirely by PanelViewModel,
// which owns every decision. Nothing here animates, so reduced motion is
// respected by construction.

import AppKit
import TfiiPanelCore
import TfiiPanelModel
import TfiiProtocol

/// One notice as shown: its text, with a warning symbol beside it so a
/// notice is never told by colour alone (datum 0.16).
public struct NoticeLine: Equatable, Sendable {
  public let text: String
  public let hasIcon: Bool
}

/// What the controller asks of the window, so its decisions (present,
/// take focus again, hide) are tested with a double: a real window's key
/// status needs a running app with a screen.
@MainActor
public protocol PanelSurface: AnyObject {
  var isVisible: Bool { get }
  var isKeyWindow: Bool { get }
  /// Shows the panel where it belongs and asks for keyboard focus.
  func present()
  /// Asks for keyboard focus again for a panel already shown.
  func takeFocus()
  func hide()
}

/// A borderless panel that can still become key, so the query field takes
/// typing while the frontmost application stays active.
public final class PanelWindow: NSPanel {
  public override var canBecomeKey: Bool { true }
  public override var canBecomeMain: Bool { false }

  /// How often the window was given a frame, each a call to the window
  /// server, for the tests to count.
  private(set) var framesGiven = 0

  public override func setFrame(_ frameRect: NSRect, display flag: Bool) {
    framesGiven += 1
    super.setFrame(frameRect, display: flag)
  }

  /// What the native and the drawn panel share: floating above the current
  /// desktop context, never animated, clear around the panel's own shape.
  @MainActor
  func configureAsSearchPanel(delegate panelDelegate: any NSWindowDelegate) {
    isFloatingPanel = true
    level = .floating
    // Shown on the space and over the full screen application in use, not
    // moved to another (section 13, above the current desktop context).
    collectionBehavior = [.moveToActiveSpace, .fullScreenAuxiliary, .transient]
    hidesOnDeactivate = false
    animationBehavior = .none
    isOpaque = false
    backgroundColor = .clear
    // Eight bits a channel, in the screen's own colours. Where the screen's
    // range is wider the layers would otherwise hold half floats, which cost
    // far more to fill and show nothing here that eight bits do not.
    depthLimit = .twentyfourBitRGB
    // The glow is the theme's shadow; the system's own is not drawn.
    hasShadow = false
    isMovable = false
    delegate = panelDelegate
    setAccessibilityLabel(TrayMenu.productName)
  }
}

/// The keys both panels take for the view model: arrows move the selection,
/// Return confirms, Escape dismisses.
@MainActor
enum PanelKeyCommands {
  /// Returns whether the command was taken.
  static func perform(_ selector: Selector, on viewModel: PanelViewModel) -> Bool {
    switch selector {
    case #selector(NSResponder.moveUp(_:)):
      viewModel.moveSelection(.up)
    case #selector(NSResponder.moveDown(_:)):
      viewModel.moveSelection(.down)
    case #selector(NSResponder.moveToBeginningOfDocument(_:)),
      #selector(NSResponder.scrollToBeginningOfDocument(_:)):
      viewModel.moveSelection(.first)
    case #selector(NSResponder.moveToEndOfDocument(_:)),
      #selector(NSResponder.scrollToEndOfDocument(_:)):
      viewModel.moveSelection(.last)
    case #selector(NSResponder.insertNewline(_:)):
      Task { await viewModel.confirm() }
    case #selector(NSResponder.cancelOperation(_:)):
      viewModel.dismiss(.escape)
    default:
      return false
    }
    return true
  }
}

/// The real window as a surface.
@MainActor
public final class PanelWindowSurface: PanelSurface {
  private let panel: PanelWindow
  /// What takes typing when the panel takes focus: the native panel's query
  /// field, or the drawn panel's view.
  private let firstResponder: NSResponder
  private let bringToFront: @MainActor (PanelWindow) -> Void
  private let pointerLocation: @MainActor () -> NSPoint

  public convenience init(panel: PanelWindow, queryField: NSTextField) {
    self.init(panel: panel, firstResponder: queryField)
  }

  /// `bringToFront` orders the panel in and gives it the keyboard. The
  /// panel takes every key typed on the Mac from then on, so a test gives
  /// one that only orders it in. `pointerLocation` chooses the screen, so a
  /// test can choose it too without moving the pointer.
  public init(
    panel: PanelWindow, firstResponder: NSResponder,
    bringToFront: @escaping @MainActor (PanelWindow) -> Void = { panel in
      panel.makeKeyAndOrderFront(nil)
    },
    pointerLocation: @escaping @MainActor () -> NSPoint = { NSEvent.mouseLocation }
  ) {
    self.panel = panel
    self.firstResponder = firstResponder
    self.bringToFront = bringToFront
    self.pointerLocation = pointerLocation
  }

  public var isVisible: Bool { panel.isVisible }
  public var isKeyWindow: Bool { panel.isKeyWindow }

  public func present() {
    // On the screen with the pointer, a third of the way down, as a
    // launcher panel sits.
    let pointer = pointerLocation()
    let screen =
      NSScreen.screens.first { candidate in candidate.frame.contains(pointer) } ?? NSScreen.main
    if let visibleFrame = screen?.visibleFrame {
      let origin = NSPoint(
        x: visibleFrame.midX - panel.frame.width / 2,
        y: visibleFrame.maxY - visibleFrame.height / 3 - panel.frame.height / 2)
      panel.setFrameOrigin(origin)
    }
    takeFocus()
  }

  public func takeFocus() {
    bringToFront(panel)
    panel.makeFirstResponder(firstResponder)
  }

  public func hide() {
    panel.orderOut(nil)
  }
}

@MainActor
public final class PanelWindowController: NSObject, NSWindowDelegate, NSTextFieldDelegate,
  NSTableViewDataSource, NSTableViewDelegate, PanelPresenter
{
  /// Shown in the empty query field, by both panels.
  public static let queryPlaceholder = "Search windows and tabs"
  static let resultColumnIdentifier = NSUserInterfaceItemIdentifier("result")
  static let noticeSymbolName = "exclamationmark.triangle.fill"

  public let panel: PanelWindow
  public let queryField: NSTextField
  public let resultsTable = NSTableView()
  private let backgroundView = AppearanceFollowingView()
  private let divider = NSView()
  private let scrollView = NSScrollView()
  let noticeStack = NSStackView()
  private let viewModel: PanelViewModel
  private let announce: @MainActor (String) -> Void
  private var styleSheet: PanelStyleSheet
  private var lastAnnouncementCount = 0
  private var lastFocusRequests = 0
  /// False under a PanelPresenterRouter, which says when to render.
  private let observesViewModel: Bool
  private let surface: any PanelSurface
  /// Set while the view model's own changes are applied to the table, so
  /// the table's selection callback does not echo them back.
  private var applyingSelection = false

  /// What the table's rows were last made from, so that a change of the
  /// selection alone does not make them all again.
  private var tabledRows: [PanelResultRow] = []
  private var tabledSelection: Int?
  /// Whether each of those rows has a line of neighbours. Finding out reads
  /// the row's text, so it is done once for each change of the results.
  private var tabledNeighbours: [Bool] = []

  /// Posts an announcement for VoiceOver.
  public static func postAnnouncement(_ text: String) {
    NSAccessibility.post(
      element: NSApp as Any, notification: .announcementRequested,
      userInfo: [
        .announcement: text,
        .priority: NSAccessibilityPriorityLevel.high.rawValue,
      ])
  }

  public init(
    viewModel: PanelViewModel, styleSheet: PanelStyleSheet,
    announce: @escaping @MainActor (String) -> Void = PanelWindowController.postAnnouncement,
    makeSurface: @MainActor (PanelWindow, NSTextField) -> any PanelSurface = PanelWindowSurface
      .init,
    observesViewModel: Bool = true
  ) {
    self.viewModel = viewModel
    self.styleSheet = styleSheet
    self.announce = announce
    self.observesViewModel = observesViewModel
    let window = PanelWindow(
      contentRect: NSRect(x: 0, y: 0, width: styleSheet.layout.panelWidth, height: 100),
      styleMask: [.borderless, .nonactivatingPanel], backing: .buffered, defer: true)
    let field = NSTextField()
    panel = window
    queryField = field
    surface = makeSurface(window, field)
    super.init()
    configurePanel()
    buildViews()
    apply(styleSheet)
    lastAnnouncementCount = viewModel.announcementCount
    // Under a PanelPresenterRouter, the router observes the view model and
    // asks this panel to render only while it is the one shown.
    if observesViewModel {
      viewModel.onChange = { [weak self] _ in
        self?.render()
      }
    }
  }

  /// Set when the theme's font could not be used.
  public var fontProblem: String? { styleSheet.fontProblem }

  public var noticeLines: [NoticeLine] {
    noticeStack.arrangedSubviews.compactMap { line in
      guard let noticeView = line as? NoticeLineView else { return nil }
      return NoticeLine(text: noticeView.label.stringValue, hasIcon: noticeView.icon.image != nil)
    }
  }

  // MARK: Building

  private func configurePanel() {
    panel.configureAsSearchPanel(delegate: self)
  }

  private func buildViews() {
    let content = NSView()
    content.wantsLayer = true
    panel.contentView = content
    backgroundView.wantsLayer = true
    backgroundView.onEffectiveAppearanceChange = { [weak self] in
      self?.applyLayerColours()
    }
    content.addSubview(backgroundView)

    queryField.isBordered = false
    queryField.drawsBackground = false
    queryField.focusRingType = .none
    queryField.placeholderString = Self.queryPlaceholder
    queryField.setAccessibilityLabel("Search")
    queryField.delegate = self
    queryField.cell?.isScrollable = true
    queryField.cell?.wraps = false
    backgroundView.addSubview(queryField)

    divider.wantsLayer = true
    divider.setAccessibilityElement(false)
    backgroundView.addSubview(divider)

    let column = NSTableColumn(identifier: Self.resultColumnIdentifier)
    column.title = "Results"
    column.resizingMask = .autoresizingMask
    resultsTable.addTableColumn(column)
    resultsTable.columnAutoresizingStyle = .lastColumnOnlyAutoresizingStyle
    resultsTable.headerView = nil
    resultsTable.backgroundColor = .clear
    resultsTable.intercellSpacing = .zero
    // `SelectionRowView` shows it.
    resultsTable.selectionHighlightStyle = .none
    resultsTable.style = .plain
    // Typing stays in the query field; the table only shows the selection.
    resultsTable.refusesFirstResponder = true
    resultsTable.dataSource = self
    resultsTable.delegate = self
    resultsTable.target = self
    resultsTable.doubleAction = #selector(rowDoubleClicked)
    resultsTable.setAccessibilityLabel("Results")
    scrollView.documentView = resultsTable
    scrollView.drawsBackground = false
    scrollView.hasVerticalScroller = true
    scrollView.autohidesScrollers = true
    scrollView.borderType = .noBorder
    scrollView.setAccessibilityLabel("Results")
    // Shown at all times without a trackpad or with "Show scroll bars:
    // Always", so VoiceOver reads it by name like every other element
    // (section 13). The scroll view keeps this scroller when the style
    // changes.
    scrollView.verticalScroller?.setAccessibilityLabel("Results")
    backgroundView.addSubview(scrollView)

    noticeStack.orientation = .vertical
    noticeStack.alignment = .leading
    noticeStack.spacing = 4
    backgroundView.addSubview(noticeStack)
    panel.initialFirstResponder = queryField
  }

  /// Restyles every view from a style sheet, such as on a theme change or a
  /// change of the system's accessibility display options.
  public func apply(_ newStyleSheet: PanelStyleSheet) {
    styleSheet = newStyleSheet
    guard let layer = backgroundView.layer else { return }
    layer.cornerRadius = styleSheet.cornerRadius
    layer.borderWidth = styleSheet.outlineWidth
    layer.masksToBounds = false
    layer.shadowOpacity = Float(styleSheet.glowOpacity)
    layer.shadowRadius = styleSheet.glowRadius
    layer.shadowOffset = .zero
    applyLayerColours()
    queryField.font = styleSheet.queryFont
    queryField.textColor = styleSheet.primaryText
    // Not read back from the field, which has no plain text once styled.
    queryField.placeholderAttributedString = NSAttributedString(
      string: Self.queryPlaceholder,
      attributes: [.foregroundColor: styleSheet.secondaryText, .font: styleSheet.queryFont])
    renderNotices(restyled: true)
    // Each row's height is asked of `heightOfRow` again.
    tabledSelection = viewModel.selectedIndex
    remakeRows()
    if observesViewModel {
      render()
    }
  }

  /// The glow is that of the panel's own outline, which is filled and so
  /// needs no working out from what the panel holds each time it is
  /// composited.
  private func shapeGlow() {
    guard let layer = backgroundView.layer else { return }
    let radius = min(layer.cornerRadius, layer.bounds.width / 2, layer.bounds.height / 2)
    let outline = CGPath(
      roundedRect: layer.bounds, cornerWidth: radius, cornerHeight: radius, transform: nil)
    if layer.shadowPath != outline {
      layer.shadowPath = outline
    }
  }

  /// Sets the layer colours, which a layer keeps as resolved, in the
  /// panel's appearance as it is now: on every restyle (a theme change, or
  /// a change of increased contrast) and whenever the appearance changes,
  /// so the panel fill, the outline and the divider follow light and dark
  /// as the text does.
  private func applyLayerColours() {
    backgroundView.effectiveAppearance.performAsCurrentDrawingAppearance {
      backgroundView.layer?.backgroundColor = styleSheet.panelFill.cgColor
      backgroundView.layer?.borderColor = styleSheet.outline.cgColor
      backgroundView.layer?.shadowColor = styleSheet.glow.cgColor
      divider.layer?.backgroundColor = styleSheet.divider.cgColor
    }
  }

  // MARK: Rendering

  /// Brings every view into line with the view model.
  public func render() {
    guard viewModel.isShown || surface.isVisible else { return }
    if !viewModel.isShown {
      // Nothing is drawn for a panel about to go: a summon makes it afresh.
      surface.hide()
      return
    }
    if queryField.stringValue != viewModel.query {
      queryField.stringValue = viewModel.query
    }
    renderRows()
    applyingSelection = true
    if let selectedIndex = viewModel.selectedIndex, selectedIndex < resultsTable.numberOfRows {
      resultsTable.selectRowIndexes(IndexSet(integer: selectedIndex), byExtendingSelection: false)
    } else {
      resultsTable.deselectAll(nil)
    }
    applyingSelection = false
    renderNotices()
    layout()
    if viewModel.announcementCount != lastAnnouncementCount {
      lastAnnouncementCount = viewModel.announcementCount
      if let announcement = viewModel.announcement {
        announce(announcement)
      }
    }
    // A summon of a panel already shown but without focus, such as after
    // the person clicked another window, asks for focus again (section 13);
    // any other change leaves focus alone.
    let focusAsked = viewModel.focusRequests != lastFocusRequests
    lastFocusRequests = viewModel.focusRequests
    if !surface.isVisible {
      surface.present()
      confirmFocus()
    } else if focusAsked && !surface.isKeyWindow {
      surface.takeFocus()
      confirmFocus()
    }
  }

  /// Makes the rows again only when the results changed; when only the
  /// selection moved, just the two rows it moved between are drawn again. A
  /// panel about to be shown always makes them, so that an application's
  /// new icon is seen.
  private func renderRows() {
    let previousSelection = tabledSelection
    tabledSelection = viewModel.selectedIndex
    guard surface.isVisible else {
      RowIcon.forgetApplicationIcons()
      remakeRows()
      return
    }
    guard viewModel.rows == tabledRows else {
      let previousNeighbours = tabledNeighbours
      noteRows()
      if tabledNeighbours == previousNeighbours {
        // As many rows, each as tall as before, so the table stands and only
        // the rows in view say something else.
        resultsTable.enumerateAvailableRowViews { _, row in
          showRow(row)
        }
      } else {
        resultsTable.reloadData()
      }
      return
    }
    guard previousSelection != tabledSelection else { return }
    for row in [previousSelection, tabledSelection].compactMap({ $0 }) {
      showRow(row)
    }
  }

  /// Shows a row in the view the table has for it. A row without one, scrolled
  /// out of view, is made when it returns.
  private func showRow(_ row: Int) {
    guard tabledRows.indices.contains(row) else { return }
    let rowView = resultsTable.view(atColumn: 0, row: row, makeIfNecessary: false)
    (rowView as? ResultRowView)?.show(
      tabledRows[row], styleSheet: styleSheet, selected: row == tabledSelection)
  }

  private func remakeRows() {
    noteRows()
    resultsTable.reloadData()
  }

  private func noteRows() {
    tabledRows = viewModel.rows
    tabledNeighbours = tabledRows.map(\.hasNeighbourLine)
  }

  /// A panel that did not become key is said, not swallowed.
  private func confirmFocus() {
    if surface.isKeyWindow {
      viewModel.panelTookFocus()
    } else {
      viewModel.panelDidNotTakeFocus()
    }
  }

  private func renderNotices(restyled: Bool = false) {
    var texts = viewModel.standingNotices
    if let notice = viewModel.notice {
      texts.insert(notice.text, at: 0)
    }
    guard restyled || texts != noticeLines.map(\.text) else { return }
    for line in noticeStack.arrangedSubviews {
      noticeStack.removeArrangedSubview(line)
      line.removeFromSuperview()
    }
    for text in texts {
      noticeStack.addArrangedSubview(NoticeLineView(text: text, styleSheet: styleSheet))
    }
  }

  /// A screen of another scale has other whole pixels for the rows.
  public func windowDidChangeBackingProperties(_ notification: Foundation.Notification) {
    NSAnimationContext.beginGrouping()
    NSAnimationContext.current.duration = 0
    resultsTable.noteHeightOfRows(
      withIndexesChanged: IndexSet(integersIn: 0..<resultsTable.numberOfRows))
    NSAnimationContext.endGrouping()
    layout()
  }

  private var askedWindowSize = NSSize.zero
  private var takenWindowFrame = NSRect.zero
  private var isPlacingViews = false
  private var placesViewsAgain = false

  /// Places every view. Resizing the window can move most of it onto a
  /// screen of another scale, and AppKit then asks for a layout in the
  /// middle of this one: that one waits its turn, so the last measurements
  /// win. Three turns are enough, and end a window that would otherwise
  /// change screens for ever.
  private func layout() {
    placesViewsAgain = true
    guard !isPlacingViews else { return }
    isPlacingViews = true
    defer { isPlacingViews = false }
    for _ in 0..<3 where placesViewsAgain {
      placesViewsAgain = false
      placeViews()
    }
  }

  /// Measures the notices and the table, and puts every view where the
  /// geometry says.
  private func placeViews() {
    let geometry = styleSheet.geometry
    noticeStack.layoutSubtreeIfNeeded()
    for line in noticeStack.arrangedSubviews {
      (line as? NoticeLineView)?.wrapWidth = geometry.innerWidth
    }
    let noticesHeight = noticeStack.arrangedSubviews.isEmpty ? 0 : noticeStack.fittingSize.height
    let rows = tabledNeighbours.enumerated().map { index, hasNeighbours in
      PanelGeometry.TableRow(
        tableRowHeight: resultsTable.rect(ofRow: index).height, hasNeighbours: hasNeighbours)
    }
    let frames = geometry.panelFrames(
      rows: rows, selectedRow: viewModel.selectedIndex, noticesHeight: noticesHeight)
    var windowFrame = panel.frame
    let top = windowFrame.maxY
    windowFrame.size = NSSize(width: frames.windowWidth, height: frames.windowHeight)
    windowFrame.origin.y = top - frames.windowHeight
    // Even a frame it already has costs a call to the window server. The
    // size is compared as asked for, since the window rounds what it takes.
    if windowFrame.size != askedWindowSize || panel.frame != takenWindowFrame {
      askedWindowSize = windowFrame.size
      panel.setFrame(windowFrame, display: false)
      takenWindowFrame = panel.frame
    }
    backgroundView.frame = NSRect(frames.panel)
    shapeGlow()
    queryField.frame = NSRect(frames.query)
    divider.frame = NSRect(frames.divider)
    scrollView.frame = NSRect(frames.list)
    scrollView.isHidden = viewModel.rows.isEmpty
    // The width a scroll bar that is always shown leaves; the table follows
    // it by itself when the bar comes, goes or changes style later.
    resultsTable.sizeLastColumnToFit()
    noticeStack.frame = NSRect(frames.notices)
    // Once the list has its height, so that the selected row ends up whole.
    if resultsTable.selectedRow >= 0 {
      resultsTable.scrollRowToVisible(resultsTable.selectedRow)
    }
  }

  // MARK: Input

  public func queryTextChanged() async {
    await viewModel.queryChanged(to: queryField.stringValue)
  }

  /// The native panel keeps only the rows it last showed.
  public func releaseWhileHidden() {
    ResultRowLine.forgetLinesKept()
  }

  /// The native panel always shows the view model.
  public var presentationProblem: String? { nil }

  /// The query field's editing commands: arrows move the selection, Return
  /// confirms, Escape dismisses. Returns whether the command was taken.
  public func handleKeyCommand(_ selector: Selector) -> Bool {
    PanelKeyCommands.perform(selector, on: viewModel)
  }

  public func controlTextDidChange(_ notification: Foundation.Notification) {
    Task { await queryTextChanged() }
  }

  public func control(
    _ control: NSControl, textView: NSTextView, doCommandBy commandSelector: Selector
  ) -> Bool {
    handleKeyCommand(commandSelector)
  }

  public func windowDidBecomeKey(_ notification: Foundation.Notification) {
    viewModel.panelTookFocus()
  }

  public func windowDidResignKey(_ notification: Foundation.Notification) {
    viewModel.dismiss(.lostFocus)
  }

  @objc private func rowDoubleClicked() {
    guard resultsTable.clickedRow >= 0 else { return }
    viewModel.select(rowAt: resultsTable.clickedRow)
    Task { await viewModel.confirm() }
  }

  // MARK: Table

  public func numberOfRows(in tableView: NSTableView) -> Int {
    tabledRows.count
  }

  public func tableView(
    _ tableView: NSTableView, viewFor tableColumn: NSTableColumn?, row: Int
  ) -> NSView? {
    guard tabledRows.indices.contains(row) else { return nil }
    let rowView =
      tableView.makeView(withIdentifier: ResultRowView.identifier, owner: nil) as? ResultRowView
      ?? ResultRowView()
    rowView.show(
      tabledRows[row], styleSheet: styleSheet, selected: row == tabledSelection)
    return rowView
  }

  public func tableView(_ tableView: NSTableView, heightOfRow row: Int) -> CGFloat {
    let hasNeighbours = tabledNeighbours.indices.contains(row) && tabledNeighbours[row]
    return styleSheet.geometry.heightForTable(
      hasNeighbours: hasNeighbours, pixelsPerUnit: panel.backingScaleFactor)
  }

  public func tableView(_ tableView: NSTableView, rowViewForRow row: Int) -> NSTableRowView? {
    let rowView =
      tableView.makeView(withIdentifier: SelectionRowView.identifier, owner: nil)
      as? SelectionRowView ?? SelectionRowView()
    rowView.styleSheet = styleSheet
    return rowView
  }

  public func tableViewSelectionDidChange(_ notification: Foundation.Notification) {
    guard !applyingSelection, resultsTable.selectedRow >= 0 else { return }
    viewModel.select(rowAt: resultsTable.selectedRow)
  }
}

/// The selected row filled as the theme's selection: inset and rounded. The
/// fill is a layer's own colour, so moving the selection draws no pixels here.
final class SelectionRowView: NSTableRowView {
  static let identifier = NSUserInterfaceItemIdentifier("selection-row")

  /// Set before the row is shown.
  var styleSheet: PanelStyleSheet? {
    didSet {
      if isSelected { needsDisplay = true }
    }
  }
  private let selectionLayer = CALayer()

  /// The fill as shown, or nil when there is none, for the tests.
  var highlightColour: CGColor? { selectionLayer.isHidden ? nil : selectionLayer.backgroundColor }

  @MainActor
  init() {
    super.init(frame: .zero)
    identifier = Self.identifier
    wantsLayer = true
  }

  required init?(coder: NSCoder) {
    nil
  }

  /// The table, which highlights nothing itself, does not ask for this.
  override var isSelected: Bool {
    didSet {
      if isSelected != oldValue { needsDisplay = true }
    }
  }

  override var wantsUpdateLayer: Bool { true }

  /// How often the highlight was brought up to date, for the tests to count.
  private(set) var updateCount = 0

  override func updateLayer() {
    updateCount += 1
    // A layer without a view animates every change unless told not to.
    CATransaction.begin()
    CATransaction.setDisableActions(true)
    if selectionLayer.superlayer == nil {
      layer?.insertSublayer(selectionLayer, at: 0)
    }
    selectionLayer.isHidden = !isSelected
    if isSelected, let styleSheet {
      selectionLayer.cornerRadius = styleSheet.layout.selectionCornerRadius
      selectionLayer.frame = bounds.insetBy(dx: styleSheet.layout.selectionInset, dy: 1)
      selectionLayer.backgroundColor = styleSheet.selectionFill.cgColor
    }
    CATransaction.commit()
  }

  override func setFrameSize(_ newSize: NSSize) {
    super.setFrameSize(newSize)
    if isSelected { needsDisplay = true }
  }

  override var interiorBackgroundStyle: NSView.BackgroundStyle {
    isSelected ? .emphasized : .normal
  }
}

/// One line of a row's text, cut short with an ellipsis where it does not fit.
struct ResultRowLine {
  let text: String
  let font: NSFont
  var colour: NSColor
  var frame = NSRect.zero

  /// The colour is the context's, so that a laid out line serves any.
  var attributedText: NSAttributedString {
    NSAttributedString(
      string: text,
      attributes: [
        .font: font,
        NSAttributedString.Key(kCTForegroundColorFromContextAttributeName as String): true,
      ])
  }

  @MainActor
  func draw(in context: CGContext, from origin: CGPoint, width: Double) {
    context.textPosition = origin
    colour.setFill()
    CTLineDraw(laidOut(width: width), context)
  }

  struct Layout: Hashable {
    let text: String
    let font: NSFont
    let width: Double
  }

  /// Room for the three lines of each of the 50 results, twice over.
  private static let maximumLinesKept = 300

  /// The lines Core Text has laid out, most of the cost of a row: a line is
  /// soon wanted again, in another colour, as the list scrolls back, or as
  /// typing brings the same results.
  @MainActor private(set) static var linesKept: [Layout: CTLine] = [:]

  @MainActor
  static func forgetLinesKept() {
    linesKept = [:]
  }

  @MainActor
  func laidOut(width: Double) -> CTLine {
    let layout = Layout(text: text, font: font, width: width)
    if let kept = Self.linesKept[layout] { return kept }
    if Self.linesKept.count >= Self.maximumLinesKept {
      Self.linesKept.removeAll(keepingCapacity: true)
    }
    let line = lineCut(to: width)
    Self.linesKept[layout] = line
    return line
  }

  private func lineCut(to width: Double) -> CTLine {
    // Core Text lets a line that ends with a space pass the width.
    let end = text.lastIndex { character in !character.isWhitespace }
    let shownLength = end.map { end in text[...end].utf16.count } ?? 0
    let shown = attributedText.attributedSubstring(
      from: NSRange(location: 0, length: shownLength))
    let whole = CTLineCreateWithAttributedString(shown)
    guard shownLength > 0, CTLineGetTypographicBounds(whole, nil, nil, nil) > width else {
      return whole
    }
    let ellipsis = CTLineCreateWithAttributedString(
      NSAttributedString(
        string: "\u{2026}", attributes: shown.attributes(at: 0, effectiveRange: nil)))
    return CTLineCreateTruncatedLine(whole, width, .end, ellipsis) ?? whole
  }
}

/// One result: its icon, its title, and the daemon's context line, which
/// names the application and the kind, with why it cannot be focused when
/// it cannot, and under it the neighbours' titles of a Thing that has them.
/// The parts are placed in whatever size the table gives the row, and drawn
/// together into its one layer, since a view for each was most of the cost of
/// showing a row (T39).
/// VoiceOver reads the row as one element with the view model's label.
final class ResultRowView: NSTableCellView {
  static let identifier = NSUserInterfaceItemIdentifier("result-row")

  private(set) var lines: [ResultRowLine] = []
  private(set) var iconFrame = NSRect.zero
  private let iconCell = NSImageCell()
  /// Set once a result is shown.
  private var shownRow: PanelResultRow?
  private var geometry: PanelGeometry?

  @MainActor
  init() {
    super.init(frame: .zero)
    identifier = Self.identifier
    setAccessibilityElement(true)
    setAccessibilityRole(.cell)
  }

  required init?(coder: NSCoder) {
    nil
  }

  override func setFrameSize(_ newSize: NSSize) {
    guard newSize != frame.size else { return }
    super.setFrameSize(newSize)
    placeParts()
  }

  private func placeParts() {
    guard let geometry else { return }
    let frames = geometry.rowFrames(
      tableRowHeight: bounds.height, rowWidth: bounds.width, hasNeighbours: lines.count > 2)
    iconFrame = NSRect(frames.icon)
    for (index, frame) in zip(lines.indices, [frames.title, frames.detail, frames.neighbours]) {
      lines[index].frame = NSRect(frame)
    }
    needsDisplay = true
  }

  /// How many rows have been drawn, for the tests to count.
  static private(set) var drawnCount = 0

  override func draw(_ dirtyRect: NSRect) {
    Self.drawnCount += 1
    guard let geometry, let context = NSGraphicsContext.current?.cgContext else { return }
    drawIcon(in: context)
    context.textMatrix = .identity
    for index in lines.indices {
      let text = geometry.textPlace(
        inLine: PanelRectangle(lines[index].frame), ascender: lines[index].font.ascender,
        pixelsPerUnit: scale)
      lines[index].draw(
        in: context, from: CGPoint(x: text.left, y: text.baseline), width: text.width)
    }
  }

  /// An icon that is a picture is drawn as pixels made once for all rows. A
  /// symbol takes its colour from the row, so it is drawn each time.
  private func drawIcon(in context: CGContext) {
    guard let icon = iconCell.image, !icon.isTemplate,
      let pixels = RowIcon.pixels(of: icon, side: iconFrame.width, scale: scale)
    else {
      iconCell.draw(withFrame: iconFrame, in: self)
      return
    }
    context.draw(pixels, in: iconFrame)
  }

  private var scale: Double { Double(window?.backingScaleFactor ?? 1) }

  /// Draws the row again only where something it shows has changed.
  @MainActor
  func show(_ row: PanelResultRow, styleSheet: PanelStyleSheet, selected: Bool) {
    let titleColour = selected ? styleSheet.selectionText : styleSheet.primaryText
    let detailColour =
      selected
      ? styleSheet.selectionText
      : (row.unavailableReason == nil ? styleSheet.secondaryText : styleSheet.dimText)
    var hasChanged = false
    if row != shownRow || styleSheet.titleFont != lines.first?.font
      || styleSheet.detailFont != lines.last?.font
    {
      shownRow = row
      lines =
        [ResultRowLine(text: row.title, font: styleSheet.titleFont, colour: titleColour)]
        + [row.detail, row.neighbourLine].compactMap { $0 }.map { text in
          ResultRowLine(text: text, font: styleSheet.detailFont, colour: detailColour)
        }
      setAccessibilityLabel(row.accessibilityLabel)
      hasChanged = true
    }
    let colours = [titleColour, detailColour, detailColour]
    for (index, colour) in zip(lines.indices, colours) where lines[index].colour != colour {
      lines[index].colour = colour
      hasChanged = true
    }
    let icon = RowIcon.image(for: row)
    if icon != iconCell.image {
      iconCell.image = icon
      hasChanged = true
    }
    if geometry != styleSheet.geometry {
      geometry = styleSheet.geometry
      hasChanged = true
    }
    if hasChanged {
      placeParts()
    }
  }
}

extension PanelRectangle {
  init(_ frame: NSRect) {
    self.init(left: frame.minX, bottom: frame.minY, width: frame.width, height: frame.height)
  }
}

extension NSRect {
  /// A frame in an unflipped view, which the geometry's rectangles are.
  init(_ rectangle: PanelRectangle) {
    self.init(
      x: rectangle.left, y: rectangle.bottom, width: rectangle.width, height: rectangle.height)
  }
}

/// A row's icon: the application's, a system symbol, or a provider's PNG,
/// whose size the protocol bounds before it is decoded (datum 0.10).
enum RowIcon {
  @MainActor
  static func image(for row: PanelResultRow) -> NSImage? {
    switch row.icon {
    case .bundle(let bundleIdentifier):
      return applicationIcon(bundleIdentifier.value)
    case .symbol(let symbolName):
      return NSImage(systemSymbolName: symbolName.value, accessibilityDescription: row.kindLabel)
    case .image(let pngBase64):
      guard let bytes = Data(base64Encoded: pngBase64.value) else { return nil }
      return NSImage(data: bytes)
    case nil:
      return applicationIcon(row.applicationBundleIdentifier)
    }
  }

  /// The icons fetched since the panel was last about to be shown: a
  /// scrolling list asks for the same few over and over.
  @MainActor private static var applicationIcons: [String: NSImage] = [:]

  /// Those icons as the pixels last drawn, by the icon.
  @MainActor private static var applicationIconPixels: [ObjectIdentifier: CGImage] = [:]

  @MainActor
  static func forgetApplicationIcons() {
    applicationIcons = [:]
    applicationIconPixels = [:]
  }

  /// An application's icon as the pixels of a square with sides of so many
  /// units on a screen of this scale, or nil for any other image. The pixels
  /// are half floats of extended range, as the system's icons are: eight bits
  /// would have their highlights toned down.
  @MainActor
  static func pixels(of icon: NSImage, side: Double, scale: Double) -> CGImage? {
    let key = ObjectIdentifier(icon)
    let pixelSide = Int((side * scale).rounded(.up))
    if let known = applicationIconPixels[key], known.width == pixelSide { return known }
    guard applicationIcons.values.contains(where: { known in known === icon }),
      let colours = CGColorSpace(name: CGColorSpace.extendedSRGB),
      let context = CGContext(
        data: nil, width: pixelSide, height: pixelSide, bitsPerComponent: 16, bytesPerRow: 0,
        space: colours,
        bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue
          | CGBitmapInfo.floatComponents.rawValue | CGBitmapInfo.byteOrder16Little.rawValue)
    else { return nil }
    context.scaleBy(x: scale, y: scale)
    NSGraphicsContext.saveGraphicsState()
    NSGraphicsContext.current = NSGraphicsContext(cgContext: context, flipped: false)
    icon.draw(in: NSRect(x: 0, y: 0, width: side, height: side))
    NSGraphicsContext.restoreGraphicsState()
    let pixels = context.makeImage()
    applicationIconPixels[key] = pixels
    return pixels
  }

  @MainActor
  private static func applicationIcon(_ bundleIdentifier: String) -> NSImage? {
    if let known = applicationIcons[bundleIdentifier] { return known }
    let icon = fetchedApplicationIcon(bundleIdentifier)
    applicationIcons[bundleIdentifier] = icon
    return icon
  }

  @MainActor
  private static func fetchedApplicationIcon(_ bundleIdentifier: String) -> NSImage? {
    guard
      let applicationURL = NSWorkspace.shared.urlForApplication(
        withBundleIdentifier: bundleIdentifier)
    else { return nil }
    return NSWorkspace.shared.icon(forFile: applicationURL.path)
  }
}

/// A notice: a warning symbol and the text, read by VoiceOver as one
/// element.
final class NoticeLineView: NSStackView {
  let icon = NSImageView()
  let label = NSTextField(wrappingLabelWithString: "")
  var wrapWidth: Double = 0 {
    didSet {
      label.preferredMaxLayoutWidth = max(wrapWidth - 24, 0)
    }
  }

  @MainActor
  init(text: String, styleSheet: PanelStyleSheet) {
    super.init(frame: .zero)
    orientation = .horizontal
    alignment = .firstBaseline
    spacing = 6
    icon.image = NSImage(
      systemSymbolName: PanelWindowController.noticeSymbolName, accessibilityDescription: "Problem")
    icon.contentTintColor = styleSheet.primaryText
    icon.setAccessibilityElement(false)
    label.stringValue = text
    label.font = styleSheet.detailFont
    label.textColor = styleSheet.primaryText
    label.setAccessibilityElement(false)
    addArrangedSubview(icon)
    addArrangedSubview(label)
    setAccessibilityElement(true)
    setAccessibilityRole(.staticText)
    setAccessibilityLabel("Problem: \(text)")
  }

  required init?(coder: NSCoder) {
    nil
  }
}

/// A view that says when its effective appearance changes, such as on a
/// switch between light and dark, so colours held by layers can be resolved
/// again.
final class AppearanceFollowingView: NSView {
  var onEffectiveAppearanceChange: (@MainActor () -> Void)?

  override func viewDidChangeEffectiveAppearance() {
    super.viewDidChangeEffectiveAppearance()
    onEffectiveAppearanceChange?()
  }
}
