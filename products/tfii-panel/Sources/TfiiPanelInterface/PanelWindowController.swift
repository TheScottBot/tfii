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

  public convenience init(panel: PanelWindow, queryField: NSTextField) {
    self.init(panel: panel, firstResponder: queryField)
  }

  /// `bringToFront` orders the panel in and gives it the keyboard. The
  /// panel takes every key typed on the Mac from then on, so a test gives
  /// one that only orders it in.
  public init(
    panel: PanelWindow, firstResponder: NSResponder,
    bringToFront: @escaping @MainActor (PanelWindow) -> Void = { panel in
      panel.makeKeyAndOrderFront(nil)
    }
  ) {
    self.panel = panel
    self.firstResponder = firstResponder
    self.bringToFront = bringToFront
  }

  public var isVisible: Bool { panel.isVisible }
  public var isKeyWindow: Bool { panel.isKeyWindow }

  public func present() {
    // On the screen with the pointer, a third of the way down, as a
    // launcher panel sits.
    let pointer = NSEvent.mouseLocation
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
  private let noticeStack = NSStackView()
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
    resultsTable.selectionHighlightStyle = .regular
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
    if let placeholder = queryField.placeholderString {
      queryField.placeholderAttributedString = NSAttributedString(
        string: placeholder,
        attributes: [.foregroundColor: styleSheet.secondaryText, .font: styleSheet.queryFont])
    }
    // Each row's height is asked of `heightOfRow` again.
    remakeRows()
    if observesViewModel {
      render()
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
    if viewModel.isShown {
      if !surface.isVisible {
        surface.present()
        confirmFocus()
      } else if focusAsked && !surface.isKeyWindow {
        surface.takeFocus()
        confirmFocus()
      }
    } else if surface.isVisible {
      surface.hide()
    }
  }

  /// Makes the rows again only when the results changed; when only the
  /// selection moved, just the two rows it moved between are drawn again. A
  /// panel about to be shown always makes them, so that an application's
  /// new icon is seen.
  private func renderRows() {
    let previousSelection = tabledSelection
    tabledSelection = viewModel.selectedIndex
    guard surface.isVisible, viewModel.rows == tabledRows else {
      remakeRows()
      return
    }
    guard previousSelection != tabledSelection else { return }
    for row in [previousSelection, tabledSelection].compactMap({ $0 })
    where viewModel.rows.indices.contains(row) {
      // A row scrolled out of view has no view, and is made when it returns.
      let rowView = resultsTable.view(atColumn: 0, row: row, makeIfNecessary: false)
      (rowView as? ResultRowView)?.show(
        viewModel.rows[row], styleSheet: styleSheet, selected: row == tabledSelection)
    }
  }

  private func remakeRows() {
    tabledRows = viewModel.rows
    resultsTable.reloadData()
  }

  /// A panel that did not become key is said, not swallowed.
  private func confirmFocus() {
    if surface.isKeyWindow {
      viewModel.panelTookFocus()
    } else {
      viewModel.panelDidNotTakeFocus()
    }
  }

  private func renderNotices() {
    var texts = viewModel.standingNotices
    if let notice = viewModel.notice {
      texts.insert(notice.text, at: 0)
    }
    guard texts != noticeLines.map(\.text) else { return }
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
    let rows = viewModel.rows.enumerated().map { index, row in
      PanelGeometry.TableRow(
        tableRowHeight: resultsTable.rect(ofRow: index).height,
        hasNeighbours: row.neighbourLine != nil)
    }
    let frames = geometry.panelFrames(
      rows: rows, selectedRow: viewModel.selectedIndex, noticesHeight: noticesHeight)
    var windowFrame = panel.frame
    let top = windowFrame.maxY
    windowFrame.size = NSSize(width: frames.windowWidth, height: frames.windowHeight)
    windowFrame.origin.y = top - frames.windowHeight
    panel.setFrame(windowFrame, display: false)
    backgroundView.frame = NSRect(frames.panel)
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

  /// The native panel keeps nothing between summons that it can give back.
  public func releaseWhileHidden() {}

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
    viewModel.rows.count
  }

  public func tableView(
    _ tableView: NSTableView, viewFor tableColumn: NSTableColumn?, row: Int
  ) -> NSView? {
    guard row < viewModel.rows.count else { return nil }
    let rowView =
      tableView.makeView(withIdentifier: ResultRowView.identifier, owner: nil) as? ResultRowView
      ?? ResultRowView()
    rowView.show(
      viewModel.rows[row], styleSheet: styleSheet, selected: row == viewModel.selectedIndex)
    return rowView
  }

  public func tableView(_ tableView: NSTableView, heightOfRow row: Int) -> CGFloat {
    let hasNeighbours =
      viewModel.rows.indices.contains(row) && viewModel.rows[row].neighbourLine != nil
    return styleSheet.geometry.heightForTable(
      hasNeighbours: hasNeighbours, pixelsPerUnit: panel.backingScaleFactor)
  }

  public func tableView(_ tableView: NSTableView, rowViewForRow row: Int) -> NSTableRowView? {
    SelectionRowView(styleSheet: styleSheet)
  }

  public func tableViewSelectionDidChange(_ notification: Foundation.Notification) {
    guard !applyingSelection, resultsTable.selectedRow >= 0 else { return }
    viewModel.select(rowAt: resultsTable.selectedRow)
  }
}

/// The selected row drawn as the theme's selection: inset, rounded, filled.
final class SelectionRowView: NSTableRowView {
  private let styleSheet: PanelStyleSheet

  @MainActor
  init(styleSheet: PanelStyleSheet) {
    self.styleSheet = styleSheet
    super.init(frame: .zero)
  }

  required init?(coder: NSCoder) {
    nil
  }

  override func drawSelection(in dirtyRect: NSRect) {
    let inset = styleSheet.layout.selectionInset
    let path = NSBezierPath(
      roundedRect: bounds.insetBy(dx: inset, dy: 1),
      xRadius: styleSheet.layout.selectionCornerRadius,
      yRadius: styleSheet.layout.selectionCornerRadius)
    styleSheet.selectionFill.setFill()
    path.fill()
  }

  override var interiorBackgroundStyle: NSView.BackgroundStyle {
    isSelected ? .emphasized : .normal
  }
}

/// One result: its icon, its title, and the daemon's context line, which
/// names the application and the kind, with why it cannot be focused when
/// it cannot, and under it the neighbours' titles of a Thing that has them.
/// The parts are placed in whatever size the table gives the row.
/// VoiceOver reads the row as one element with the view model's
/// label; the parts inside are not read again.
final class ResultRowView: NSTableCellView {
  static let identifier = NSUserInterfaceItemIdentifier("result-row")

  private let iconView = NSImageView()
  private let titleLabel = NSTextField(labelWithString: "")
  private let detailLabel = NSTextField(labelWithString: "")
  private let neighbourLabel = NSTextField(labelWithString: "")
  /// Set once a result is shown.
  private var geometry: PanelGeometry?

  @MainActor
  init() {
    super.init(frame: .zero)
    identifier = Self.identifier
    for part in [iconView, titleLabel, detailLabel, neighbourLabel] as [NSView] {
      part.setAccessibilityElement(false)
      addSubview(part)
    }
    titleLabel.lineBreakMode = .byTruncatingTail
    detailLabel.lineBreakMode = .byTruncatingTail
    neighbourLabel.lineBreakMode = .byTruncatingTail
    setAccessibilityElement(true)
    setAccessibilityRole(.cell)
  }

  required init?(coder: NSCoder) {
    nil
  }

  override func setFrameSize(_ newSize: NSSize) {
    super.setFrameSize(newSize)
    placeParts()
  }

  private func placeParts() {
    guard let geometry else { return }
    let frames = geometry.rowFrames(
      tableRowHeight: bounds.height, rowWidth: bounds.width,
      hasNeighbours: !neighbourLabel.isHidden)
    iconView.frame = NSRect(frames.icon)
    titleLabel.frame = NSRect(frames.title)
    detailLabel.frame = NSRect(frames.detail)
    neighbourLabel.frame = NSRect(frames.neighbours)
  }

  @MainActor
  func show(_ row: PanelResultRow, styleSheet: PanelStyleSheet, selected: Bool) {
    titleLabel.stringValue = row.title
    titleLabel.font = styleSheet.titleFont
    titleLabel.textColor = selected ? styleSheet.selectionText : styleSheet.primaryText
    detailLabel.stringValue = row.detail
    neighbourLabel.stringValue = row.neighbourLine ?? ""
    neighbourLabel.isHidden = row.neighbourLine == nil
    for label in [detailLabel, neighbourLabel] {
      label.font = styleSheet.detailFont
      label.textColor =
        selected
        ? styleSheet.selectionText
        : (row.unavailableReason == nil ? styleSheet.secondaryText : styleSheet.dimText)
    }
    iconView.image = RowIcon.image(for: row)
    setAccessibilityLabel(row.accessibilityLabel)
    geometry = styleSheet.geometry
    placeParts()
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

  @MainActor
  private static func applicationIcon(_ bundleIdentifier: String) -> NSImage? {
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
