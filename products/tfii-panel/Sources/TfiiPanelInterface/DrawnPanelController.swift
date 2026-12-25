// The drawn panel on macOS (section 13, WD21, WE14): a borderless non
// activating panel whose one layer shows a frame the Rust renderer drew
// from the view model and the theme. Typing comes through NSTextInputClient,
// so dead keys, input methods, dictation and the character viewer work as
// in any text field; the field, the count, the list and its rows are
// accessibility elements placed where the frame drew them; and the frame,
// the renderer's glyph images and background, the icons and the mapped font
// files are released whenever the panel is hidden.

import AppKit
import CTfiiDrawnPanelFFI
import TfiiPanelCore
import TfiiPanelModel
import TfiiProtocol

/// The panel's one view: it shows the frame, takes typing, and holds the
/// accessibility elements.
@MainActor
public final class DrawnPanelView: NSView, @preconcurrency NSTextInputClient {
  /// The last query change sent to the view model, so a test can wait for
  /// it.
  public private(set) var lastQueryChange: Task<Void, Never>?
  /// The query as typed, ahead of the view model while a change is on its
  /// way.
  private(set) var typedText = ""
  /// Text an input method is composing, shown underlined and not yet in the
  /// query.
  private(set) var composingText = ""
  /// Where the composing text stands in the typed text, as UTF-16 offsets:
  /// the typed text it replaces, empty at the end unless an input method
  /// reconverts text already typed.
  private var composingReplaces = NSRange(location: 0, length: 0)
  /// The input method's selection within the composing text.
  private var composingSelection = NSRange(location: 0, length: 0)
  private var changesInFlight = 0
  /// Where the caret was drawn, in the view's coordinates.
  var caretRect = NSRect.zero
  var elements: [NSAccessibilityElement] = []

  var onQueryEdited: ((String) async -> Void)?
  /// An edit was refused, since the query would pass the protocol's bound.
  var onQueryRefused: (() -> Void)?
  var onComposingChanged: (() -> Void)?
  var onCommand: ((Selector) -> Bool)?
  var onClick: ((NSPoint, Int) -> Void)?
  var onAppearanceChange: (() -> Void)?

  public override var isFlipped: Bool { true }
  public override var acceptsFirstResponder: Bool { true }
  public override var wantsUpdateLayer: Bool { true }

  /// Takes the view model's query when no change of the panel's own is on
  /// its way, and forgets composing text when the panel is hidden.
  func follow(query: String, shown: Bool) {
    if !shown {
      composingText = ""
      composingReplaces = NSRange(location: 0, length: 0)
      inputContext?.discardMarkedText()
    }
    if changesInFlight == 0 && composingText.isEmpty {
      typedText = query
    }
  }

  /// Whether text is within the view model's query bound: 512 scalars, as
  /// `Query` counts them. An edit past it is refused whole, never cut.
  static func fitsQueryBound(_ text: String) -> Bool {
    text.unicodeScalars.count <= Query.maximumLength
  }

  private func edit(to text: String) {
    guard Self.fitsQueryBound(text) else {
      onQueryRefused?()
      return
    }
    typedText = text
    changesInFlight += 1
    let previous = lastQueryChange
    lastQueryChange = Task { [weak self] in
      await previous?.value
      await self?.onQueryEdited?(text)
      self?.changesInFlight -= 1
    }
  }

  // MARK: Keys

  /// What Command V pastes from: a test gives one of its own, so that it
  /// never replaces what is on the clipboard.
  var pasteboard = NSPasteboard.general

  public override func keyDown(with event: NSEvent) {
    if inputContext?.handleEvent(event) != true {
      interpretKeyEvents([event])
    }
  }

  public override func performKeyEquivalent(with event: NSEvent) -> Bool {
    let modifiers = event.modifierFlags.intersection(.deviceIndependentFlagsMask)
    guard modifiers == .command, event.charactersIgnoringModifiers == "v" else {
      return super.performKeyEquivalent(with: event)
    }
    paste(from: pasteboard)
    return true
  }

  @objc public func paste(_ sender: Any?) {
    paste(from: pasteboard)
  }

  /// Pastes plain text, each line break as a space: the query is one line.
  public func paste(from pasteboard: NSPasteboard) {
    guard let pasted = pasteboard.string(forType: .string) else { return }
    let oneLine = pasted.split(omittingEmptySubsequences: false) { character in
      character.isNewline
    }
    .joined(separator: " ")
    insertText(oneLine, replacementRange: NSRange(location: NSNotFound, length: 0))
  }

  public override func doCommand(by selector: Selector) {
    switch selector {
    case #selector(NSResponder.deleteBackward(_:)):
      guard !typedText.isEmpty else { return }
      edit(to: String(typedText.dropLast()))
    case #selector(NSResponder.deleteWordBackward(_:)):
      let trimmed = typedText.reversed().drop { character in character.isWhitespace }
        .drop { character in !character.isWhitespace }
      edit(to: String(trimmed.reversed()))
    case #selector(NSResponder.deleteToBeginningOfLine(_:)),
      #selector(NSResponder.deleteToBeginningOfParagraph(_:)):
      edit(to: "")
    default:
      _ = onCommand?(selector)
    }
  }

  // MARK: NSTextInputClient

  /// The whole text as an input method sees it: the query with the
  /// composing text in place of what it replaces.
  var wholeText: String {
    guard !composingText.isEmpty else { return typedText }
    return replacing(composingReplaces, of: typedText, with: composingText)
  }

  /// The typed text before the composing text, and after it.
  var typedAroundComposing: (before: String, after: String) {
    guard !composingText.isEmpty else { return (typedText, "") }
    let typed = typedText as NSString
    let start = min(composingReplaces.location, typed.length)
    let end = min(NSMaxRange(composingReplaces), typed.length)
    return (typed.substring(to: start), typed.substring(from: end))
  }

  /// A UTF-16 range kept within a text of the length; not found is the end.
  static func clipped(_ range: NSRange, toLength length: Int) -> NSRange {
    let location = range.location == NSNotFound ? length : min(max(range.location, 0), length)
    return NSRange(location: location, length: min(max(range.length, 0), length - location))
  }

  /// A UTF-16 range clipped to the text and widened to whole characters,
  /// so no surrogate pair or composed sequence is split: an empty range
  /// moves to the start of the character it falls within.
  static func snapped(_ range: NSRange, in text: NSString) -> NSRange {
    let clipped = Self.clipped(range, toLength: text.length)
    guard clipped.length == 0 else { return text.rangeOfComposedCharacterSequences(for: clipped) }
    guard clipped.location < text.length else { return clipped }
    let start = text.rangeOfComposedCharacterSequence(at: clipped.location).location
    return NSRange(location: start, length: 0)
  }

  /// The text with a UTF-16 range replaced, the range snapped to whole
  /// characters of the text.
  private func replacing(_ range: NSRange, of text: String, with replacement: String) -> String {
    let whole = text as NSString
    return whole.replacingCharacters(in: Self.snapped(range, in: whole), with: replacement)
  }

  private func plainString(_ string: Any) -> String {
    (string as? NSAttributedString)?.string ?? (string as? String) ?? ""
  }

  /// Commits text. The replacement range, in the whole text as an input
  /// method sees it, is honoured while composing and otherwise: dictation,
  /// the character viewer and a reconversion replace what they name; with
  /// none, the composing text is replaced, or the text goes at the end.
  public func insertText(_ string: Any, replacementRange: NSRange) {
    let inserted = plainString(string)
    let whole = wholeText
    let replaced: NSRange
    if replacementRange.location != NSNotFound {
      replaced = replacementRange
    } else if !composingText.isEmpty {
      replaced = markedRange()
    } else {
      replaced = NSRange(location: (whole as NSString).length, length: 0)
    }
    composingText = ""
    edit(to: replacing(replaced, of: whole, with: inserted))
    onComposingChanged?()
  }

  /// Composes text. The replacement range, in the whole text, names typed
  /// text the composition takes the place of, as a reconversion does; with
  /// none, the composition replaces the one before it, or goes at the end.
  /// The typed text is left as it is until the composition is committed.
  public func setMarkedText(_ string: Any, selectedRange: NSRange, replacementRange: NSRange) {
    let composing = plainString(string)
    let typedLength = (typedText as NSString).length
    var replaces = composingReplaces
    if replacementRange.location == NSNotFound {
      if composingText.isEmpty {
        replaces = NSRange(location: typedLength, length: 0)
      }
    } else if composingText.isEmpty {
      replaces = Self.snapped(replacementRange, in: typedText as NSString)
    } else {
      // A range across a composition under way: what it does not cover is
      // typed, and the new composition stands where the range began.
      let whole = wholeText
      let snapped = Self.snapped(replacementRange, in: whole as NSString)
      let typed = replacing(snapped, of: whole, with: "")
      guard Self.fitsQueryBound(typed + composing) else {
        onQueryRefused?()
        return
      }
      edit(to: typed)
      replaces = NSRange(location: snapped.location, length: 0)
    }
    guard Self.fitsQueryBound(replacing(replaces, of: typedText, with: composing)) else {
      onQueryRefused?()
      return
    }
    composingText = composing
    composingReplaces = composing.isEmpty ? NSRange(location: 0, length: 0) : replaces
    composingSelection = selectedRange
    onComposingChanged?()
  }

  public func unmarkText() {
    guard !composingText.isEmpty else { return }
    let committed = wholeText
    composingText = ""
    edit(to: committed)
  }

  public func selectedRange() -> NSRange {
    if composingText.isEmpty {
      return NSRange(location: typedText.utf16.count, length: 0)
    }
    return NSRange(
      location: composingReplaces.location + composingSelection.location,
      length: composingSelection.length)
  }

  public func markedRange() -> NSRange {
    guard !composingText.isEmpty else { return NSRange(location: NSNotFound, length: 0) }
    return NSRange(location: composingReplaces.location, length: composingText.utf16.count)
  }

  public func hasMarkedText() -> Bool { !composingText.isEmpty }

  public func attributedSubstring(forProposedRange range: NSRange, actualRange: NSRangePointer?)
    -> NSAttributedString?
  {
    let text = wholeText as NSString
    let clipped = NSIntersectionRange(range, NSRange(location: 0, length: text.length))
    actualRange?.pointee = clipped
    return NSAttributedString(string: text.substring(with: clipped))
  }

  public func validAttributesForMarkedText() -> [NSAttributedString.Key] { [] }

  /// The caret, on the screen, for an input method's candidate window: at
  /// the end of the marked text, wherever in the query it stands.
  public func firstRect(forCharacterRange range: NSRange, actualRange: NSRangePointer?) -> NSRect {
    actualRange?.pointee = NSRange(location: range.location, length: 0)
    guard let window else { return .zero }
    return window.convertToScreen(convert(caretRect, to: nil))
  }

  public func characterIndex(for point: NSPoint) -> Int { wholeText.utf16.count }

  // MARK: Mouse and appearance

  public override func mouseDown(with event: NSEvent) {
    onClick?(convert(event.locationInWindow, from: nil), event.clickCount)
  }

  public override func viewDidChangeEffectiveAppearance() {
    super.viewDidChangeEffectiveAppearance()
    onAppearanceChange?()
  }

  // MARK: Accessibility

  public override func isAccessibilityElement() -> Bool { false }

  public override func accessibilityChildren() -> [Any]? { elements }
}

@MainActor
public final class DrawnPanelController: NSObject, NSWindowDelegate, PanelPresenter {
  public let panel: PanelWindow
  public let panelView = DrawnPanelView()
  /// Where the last frame drew everything.
  public private(set) var lastReport: TfiiDrawnPanelReport?
  /// Why the panel could not draw, when it could not: the panel is hidden,
  /// and the router shows the native panel in its place.
  public private(set) var drawingProblem: String?

  private let viewModel: PanelViewModel
  private let log: PanelLog
  private let announce: @MainActor (String) -> Void
  private let surface: any PanelSurface
  private var styleSheet: PanelStyleSheet
  private var renderer: DrawnPanelRenderer?
  private var fonts: DrawnPanelFontFiles?
  private var framePixelBytes = 0
  /// Each icon drawn at the frame's icon size, until the panel is hidden.
  private var iconPixels: [String: [UInt8]] = [:]
  private var scrollAnchorRow = 0
  private var lastAnnouncementCount = 0
  private var lastFocusRequests = 0
  private var lastSelectedThing: String?

  private let fieldElement = NSAccessibilityElement()
  private let countElement = NSAccessibilityElement()
  private let listElement = NSAccessibilityElement()
  private var rowElements: [NSAccessibilityElement] = []

  public init(
    viewModel: PanelViewModel, styleSheet: PanelStyleSheet,
    announce: @escaping @MainActor (String) -> Void = PanelWindowController.postAnnouncement,
    makeSurface: @MainActor (PanelWindow, NSResponder) -> any PanelSurface = {
      panel, firstResponder in PanelWindowSurface(panel: panel, firstResponder: firstResponder)
    },
    log: PanelLog = .standardError
  ) {
    self.viewModel = viewModel
    self.styleSheet = styleSheet
    self.announce = announce
    self.log = log
    panel = PanelWindow(
      contentRect: NSRect(x: 0, y: 0, width: styleSheet.layout.panelWidth, height: 100),
      styleMask: [.borderless, .nonactivatingPanel], backing: .buffered, defer: true)
    surface = makeSurface(panel, panelView)
    super.init()
    panel.configureAsSearchPanel(delegate: self)
    panelView.wantsLayer = true
    panelView.layerContentsRedrawPolicy = .never
    panelView.layer?.contentsGravity = .resize
    panel.contentView = panelView
    panel.initialFirstResponder = panelView
    lastAnnouncementCount = viewModel.announcementCount
    connectView()
    buildElements()
  }

  /// Everything held while shown: the frame, the renderer's glyph images
  /// and background, and the icons. The font files are mapped, not read,
  /// and are let go with the rest.
  public var heldBytes: Int {
    framePixelBytes + (renderer?.heldBytes ?? 0)
      + iconPixels.values.reduce(0) { total, pixels in total + pixels.count }
  }

  /// The font files mapped while shown.
  public var mappedFontBytes: Int { fonts?.mappedBytes ?? 0 }

  public var presentationProblem: String? { drawingProblem }

  /// Restyles the panel, such as on a theme change. The router renders the
  /// panel shown afterwards.
  public func apply(_ newStyleSheet: PanelStyleSheet) {
    styleSheet = newStyleSheet
    fonts = nil
    iconPixels = [:]
  }

  private func connectView() {
    panelView.onQueryEdited = { [weak self] text in
      await self?.viewModel.queryChanged(to: text)
    }
    panelView.onQueryRefused = { [weak self] in self?.viewModel.queryEditRefusedAsTooLong() }
    panelView.onComposingChanged = { [weak self] in self?.render() }
    panelView.onCommand = { [weak self] selector in
      guard let self else { return false }
      return PanelKeyCommands.perform(selector, on: self.viewModel)
    }
    panelView.onClick = { [weak self] point, clickCount in
      self?.clicked(at: point, clickCount: clickCount)
    }
    panelView.onAppearanceChange = { [weak self] in
      guard let self, self.viewModel.isShown else { return }
      self.render()
    }
  }

  // MARK: Rendering

  public func render() {
    panelView.follow(query: viewModel.query, shown: viewModel.isShown)
    guard viewModel.isShown else {
      if surface.isVisible {
        surface.hide()
      }
      releaseWhileHidden()
      return
    }
    drawingProblem = nil
    switch drawFrame() {
    case .success: break
    case .failure(let failure):
      // The panel stays up: the router shows the native panel first and
      // then hides this one, so a frame refused for any reason never
      // leaves the person with no panel.
      drawingProblem = failure.explanation
      log.record("drawn_panel_failed", ["reason": failure.category])
      return
    }
    announceChanges()
    let focusAsked = viewModel.focusRequests != lastFocusRequests
    lastFocusRequests = viewModel.focusRequests
    if !surface.isVisible {
      surface.present()
      confirmFocus()
      // On a screen of another scale than the one guessed, drawn again.
      if let report = lastReport,
        abs(scale() * panelView.frame.width - Double(report.width_pixels)) > 0.5
      {
        _ = drawFrame()
      }
    } else if focusAsked && !surface.isKeyWindow {
      surface.takeFocus()
      confirmFocus()
    }
  }

  private func confirmFocus() {
    if surface.isKeyWindow {
      viewModel.panelTookFocus()
    } else {
      viewModel.panelDidNotTakeFocus()
    }
  }

  /// The scale of the screen the panel is on, or will be shown on.
  private func scale() -> Double {
    if panel.isVisible, let screen = panel.screen {
      return screen.backingScaleFactor
    }
    let pointer = NSEvent.mouseLocation
    let screen =
      NSScreen.screens.first { candidate in candidate.frame.contains(pointer) } ?? NSScreen.main
    return Double(screen?.backingScaleFactor ?? 1)
  }

  private func drawFrame() -> Result<Void, DrawnPanelFailure> {
    if fonts == nil {
      switch DrawnPanelFontFiles.load(for: styleSheet.titleFont) {
      case .success(let loaded): fonts = loaded
      case .failure(let failure): return .failure(failure)
      }
    }
    guard let fonts else { return .success(()) }
    let renderer = self.renderer ?? DrawnPanelRenderer()
    self.renderer = renderer
    let scale = scale()
    let theme = TfiiDrawnPanelTheme(styleSheet: styleSheet, appearance: panel.effectiveAppearance)
    let content = content(scale: scale)
    // CoreText is asked for a font for any character the fonts held do not
    // draw, so no text is drawn as empty boxes.
    for text in [
      content.query, content.markedText, content.queryAfterMarked, content.placeholder,
      content.resultCount,
    ]
      + content.rows.flatMap({ row in [row.title, row.detail, row.neighbours] }) + content.notices
    {
      fonts.cover(text)
    }
    let frame: DrawnPanelFrame
    switch renderer.render(theme: theme, fonts: fonts, content: content, scale: scale) {
    case .success(let drawn): frame = drawn
    case .failure(let failure): return .failure(failure)
    }
    show(frame, scale: scale)
    return .success(())
  }

  /// What one frame shows; internal so a test can read the rows' text.
  func content(scale: Double) -> DrawnPanelContent {
    let iconSide = Int((styleSheet.layout.iconSize * scale).rounded())
    let rows = viewModel.rows.map { row in
      DrawnPanelRowContent(
        title: row.title,
        detail: row.detail, neighbours: row.neighbourLine ?? "",
        unavailable: row.unavailableReason != nil, iconPixels: icon(for: row, side: iconSide))
    }
    var notices = viewModel.standingNotices
    if let notice = viewModel.notice {
      notices.insert(notice.text, at: 0)
    }
    // A composition stands at the end of the typed text, or, reconverting
    // a word before the end, between the typed text around it, with the
    // caret at its end.
    let typed = panelView.typedAroundComposing
    return DrawnPanelContent(
      query: typed.before, markedText: panelView.composingText, queryAfterMarked: typed.after,
      placeholder: PanelWindowController.queryPlaceholder,
      resultCount: PanelViewModel.resultCountText(viewModel.rows.count), rows: rows,
      iconSidePixels: UInt32(iconSide), selectedRow: viewModel.selectedIndex,
      scrollAnchorRow: scrollAnchorRow, notices: notices)
  }

  /// A row's icon as premultiplied BGRA, drawn once a summon for each icon.
  private func icon(for row: PanelResultRow, side: Int) -> [UInt8]? {
    guard side > 0 else { return nil }
    let key =
      "\(side) \(row.icon.map { icon in String(describing: icon) } ?? row.applicationBundleIdentifier)"
    if let known = iconPixels[key] {
      return known
    }
    guard let image = RowIcon.image(for: row) else { return nil }
    guard let colourSpace = CGColorSpace(name: CGColorSpace.sRGB) else { return nil }
    var pixels = [UInt8](repeating: 0, count: side * side * 4)
    let drawn = pixels.withUnsafeMutableBytes { bytes -> Bool in
      guard
        let context = CGContext(
          data: bytes.baseAddress, width: side, height: side, bitsPerComponent: 8,
          bytesPerRow: side * 4, space: colourSpace,
          bitmapInfo: CGBitmapInfo.byteOrder32Little.rawValue
            | CGImageAlphaInfo.premultipliedFirst.rawValue)
      else { return false }
      NSGraphicsContext.saveGraphicsState()
      NSGraphicsContext.current = NSGraphicsContext(cgContext: context, flipped: false)
      image.draw(in: NSRect(x: 0, y: 0, width: side, height: side))
      NSGraphicsContext.restoreGraphicsState()
      return true
    }
    guard drawn else { return nil }
    iconPixels[key] = pixels
    return pixels
  }

  private func show(_ frame: DrawnPanelFrame, scale: Double) {
    let report = frame.report
    lastReport = report
    scrollAnchorRow = report.first_visible_row
    framePixelBytes = frame.pixelBytes
    let size = NSSize(
      width: Double(report.width_pixels) / scale, height: Double(report.height_pixels) / scale)
    if panel.frame.size != size {
      var placed = panel.frame
      let top = placed.maxY
      placed.size = size
      placed.origin.y = top - size.height
      panel.setFrame(placed, display: false)
    }
    panelView.frame = NSRect(origin: .zero, size: size)
    CATransaction.begin()
    CATransaction.setDisableActions(true)
    panelView.layer?.contentsScale = scale
    panelView.layer?.contents = frame.image
    CATransaction.commit()
    panelView.caretRect = viewRect(report.caret, scale: scale)
    updateElements(report, scale: scale)
  }

  private func viewRect(_ rect: TfiiDrawnPanelRect, scale: Double) -> NSRect {
    NSRect(
      x: rect.left / scale, y: rect.top / scale, width: rect.width / scale,
      height: rect.height / scale)
  }

  /// The part of the list the notices take, at its top, in pixels.
  private func noticeArea(_ report: TfiiDrawnPanelReport) -> TfiiDrawnPanelRect {
    var area = report.list
    area.height = Double(report.notice_slots) * report.three_line_row_height
    return area
  }

  /// The rows drawn, from the first visible one, in pixels: under the
  /// notices, one under the other, each as tall as the renderer says a row
  /// of its lines is.
  private func visibleRowRects(_ report: TfiiDrawnPanelReport) -> [TfiiDrawnPanelRect] {
    let notices = noticeArea(report)
    var top = notices.top + notices.height
    return viewModel.rows.dropFirst(report.first_visible_row).prefix(report.visible_row_count)
      .map { row in
        var rect = report.list
        rect.top = top
        rect.height =
          row.neighbourLine == nil ? report.two_line_row_height : report.three_line_row_height
        top += rect.height
        return rect
      }
  }

  private func clicked(at point: NSPoint, clickCount: Int) {
    guard let report = lastReport else { return }
    let scale = Double(report.width_pixels) / max(panelView.frame.width, 1)
    let pixelX = point.x * scale
    let pixelY = point.y * scale
    let clickedRow = visibleRowRects(report).firstIndex { rect in
      pixelX >= rect.left && pixelX < rect.left + rect.width && pixelY >= rect.top
        && pixelY < rect.top + rect.height
    }
    guard let clickedRow else { return }
    viewModel.select(rowAt: report.first_visible_row + clickedRow)
    if clickCount == 2 {
      Task { await viewModel.confirm() }
    }
  }

  // MARK: Announcements

  private func announceChanges() {
    var countAnnounced = false
    if viewModel.announcementCount != lastAnnouncementCount {
      lastAnnouncementCount = viewModel.announcementCount
      if let announcement = viewModel.announcement {
        announce(announcement)
        countAnnounced = true
      }
    }
    let selected = viewModel.selectedIndex.map { index in viewModel.rows[index] }
    let selectedThing = selected.map { row in row.thingId.value }
    if selectedThing != lastSelectedThing {
      let moved = lastSelectedThing != nil
      lastSelectedThing = selectedThing
      if moved, !countAnnounced, let selected {
        announce(selected.accessibilityLabel)
      }
      NSAccessibility.post(element: listElement, notification: .selectedChildrenChanged)
    }
  }

  // MARK: Accessibility

  private func buildElements() {
    fieldElement.setAccessibilityRole(.textField)
    fieldElement.setAccessibilityLabel("Search")
    fieldElement.setAccessibilityPlaceholderValue(PanelWindowController.queryPlaceholder)
    fieldElement.setAccessibilityParent(panelView)
    countElement.setAccessibilityRole(.staticText)
    countElement.setAccessibilityLabel("Result count")
    countElement.setAccessibilityParent(panelView)
    listElement.setAccessibilityRole(.list)
    listElement.setAccessibilityLabel("Results")
    listElement.setAccessibilityParent(panelView)
  }

  private func screenRect(_ rect: TfiiDrawnPanelRect, scale: Double) -> NSRect {
    panel.convertToScreen(panelView.convert(viewRect(rect, scale: scale), to: nil))
  }

  private func updateElements(_ report: TfiiDrawnPanelReport, scale: Double) {
    let query = panelView.wholeText
    if (fieldElement.accessibilityValue() as? String) != query {
      fieldElement.setAccessibilityValue(query)
      NSAccessibility.post(element: fieldElement, notification: .valueChanged)
    }
    fieldElement.setAccessibilityFrame(screenRect(report.query_field, scale: scale))
    countElement.setAccessibilityValue(PanelViewModel.resultCountText(viewModel.rows.count))
    countElement.setAccessibilityFrame(screenRect(report.result_count, scale: scale))
    listElement.setAccessibilityFrame(screenRect(report.list, scale: scale))
    let firstVisible = report.first_visible_row
    let visibleRects = visibleRowRects(report)
    rowElements = viewModel.rows.enumerated().map { index, row in
      let element = NSAccessibilityElement()
      element.setAccessibilityRole(.row)
      element.setAccessibilityLabel(row.accessibilityLabel)
      element.setAccessibilitySelected(index == viewModel.selectedIndex)
      element.setAccessibilityParent(listElement)
      element.setAccessibilityIndex(index)
      // A row scrolled out of view has no place on the screen.
      if visibleRects.indices.contains(index - firstVisible) {
        element.setAccessibilityFrame(
          screenRect(visibleRects[index - firstVisible], scale: scale))
      }
      return element
    }
    listElement.setAccessibilityChildren(rowElements)
    listElement.setAccessibilitySelectedChildren(
      viewModel.selectedIndex.map { index in [rowElements[index]] } ?? [])
    var noticeTexts = viewModel.standingNotices
    if let notice = viewModel.notice {
      noticeTexts.insert(notice.text, at: 0)
    }
    let noticeArea = noticeArea(report)
    let noticeElements = noticeTexts.map { text in
      let element = NSAccessibilityElement()
      element.setAccessibilityRole(.staticText)
      element.setAccessibilityLabel("Problem: \(text)")
      element.setAccessibilityParent(panelView)
      element.setAccessibilityFrame(screenRect(noticeArea, scale: scale))
      return element
    }
    panelView.elements = [fieldElement, countElement, listElement] + noticeElements
  }

  // MARK: Hiding

  /// Hides the panel if shown, and lets go of every buffer: the frame, the
  /// renderer's glyph images and background, the icons and the mapped font
  /// files.
  public func releaseWhileHidden() {
    if surface.isVisible {
      surface.hide()
    }
    panelView.layer?.contents = nil
    framePixelBytes = 0
    renderer?.release()
    renderer = nil
    fonts = nil
    iconPixels = [:]
    lastReport = nil
    scrollAnchorRow = 0
    lastSelectedThing = nil
    rowElements = []
    listElement.setAccessibilityChildren([])
    panelView.elements = []
  }

  // MARK: Window

  public func windowDidBecomeKey(_ notification: Foundation.Notification) {
    viewModel.panelTookFocus()
  }

  public func windowDidResignKey(_ notification: Foundation.Notification) {
    // A panel that could not draw is giving way to the native panel, which
    // takes key: that is not the person leaving.
    guard drawingProblem == nil else { return }
    viewModel.dismiss(.lostFocus)
  }
}
