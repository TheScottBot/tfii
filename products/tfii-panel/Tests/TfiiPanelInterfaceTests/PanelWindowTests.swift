import AppKit
import TfiiPanelCore
import TfiiPanelModel
import TfiiProtocol
import XCTest

@testable import TfiiPanelInterface

/// A client answering every search with the same results and every focus
/// as the test sets.
final class FixedClient: PanelDaemonClient, @unchecked Sendable {
  var results: [SearchResult]
  var focusAnswer: Result<FocusOutcome, DaemonCallFailure> = .success(.focused)

  init(results: [SearchResult]) {
    self.results = results
  }

  func search(_ query: Query) async -> Result<DaemonSearchAnswer, DaemonCallFailure> {
    .success(DaemonSearchAnswer(results: results, kinds: []))
  }

  func focus(_ thingId: ThingId) async -> Result<FocusOutcome, DaemonCallFailure> {
    focusAnswer
  }
}

/// The native panel: a non activating panel that takes typing at once, with
/// every element labelled for VoiceOver and the result count announced
/// (section 13, datum 0.16).
@MainActor
final class PanelWindowTests: UnseenWindowsTestCase {
  private var announcements: [String] = []

  static func result(_ identifier: String, title: String) throws -> SearchResult {
    SearchResult(
      thing: Thing(
        id: try ThingId(identifier), provider: try ProviderId("macos-windows"),
        details: ThingDetails(
          title: try Title(title), kind: try Kind("window"),
          application: Application(
            bundleIdentifier: try BundleIdentifier("com.apple.finder"),
            displayName: try DisplayName("Finder")),
          focusable: .focusable)),
      context: try ContextLine("Finder · Window · Documents"))
  }

  func makeController(results: [SearchResult]) throws -> (
    PanelWindowController, PanelViewModel
  ) {
    try makeController(client: FixedClient(results: results))
  }

  func makeController(client: FixedClient) throws -> (
    PanelWindowController, PanelViewModel
  ) {
    _ = NSApplication.shared
    announcements = []
    let viewModel = PanelViewModel(client: client, log: PanelLog { _ in })
    let thyme = try PanelResources.loadBuiltInTheme(.thyme).get().theme
    let controller = PanelWindowController(
      viewModel: viewModel, styleSheet: PanelStyleSheet(theme: thyme, preferences: .none),
      announce: { [unowned self] text in self.announcements.append(text) },
      makeSurface: { panel, queryField in
        KeyedWindowSurface(UnseenWindows.surface(panel: panel, queryField: queryField))
      })
    return (controller, viewModel)
  }

  /// The panel summoned and showing two results.
  private func shownWithTwoResults() async throws -> (PanelWindowController, PanelViewModel) {
    let (controller, viewModel) = try makeController(
      results: [
        try Self.result("thing-1", title: "Report"), try Self.result("thing-2", title: "Notes"),
      ])
    await viewModel.summon(by: .link)
    await viewModel.queryChanged(to: "r")
    return (controller, viewModel)
  }

  /// Every view that is an accessibility element, depth first.
  private func accessibilityElements(in view: NSView) -> [NSView] {
    (view.isAccessibilityElement() && !view.isHidden ? [view] : [])
      + view.subviews.flatMap { subview in accessibilityElements(in: subview) }
  }

  func testThePanelIsNonActivatingTakesKeyAndNeverAnimates() throws {
    let (controller, _) = try makeController(results: [])
    let panel = controller.panel
    XCTAssertTrue(panel.styleMask.contains(.nonactivatingPanel))
    XCTAssertTrue(panel.canBecomeKey)
    XCTAssertEqual(panel.animationBehavior, .none)
    XCTAssertTrue(panel.collectionBehavior.contains(.moveToActiveSpace))
    XCTAssertTrue(panel.collectionBehavior.contains(.fullScreenAuxiliary))
    XCTAssertTrue(panel.hidesOnDeactivate == false)
  }

  func testSummoningShowsThePanelWithTheQueryFieldFirstResponder() async throws {
    let (controller, viewModel) = try makeController(results: [])
    await viewModel.summon(by: .link)
    XCTAssertTrue(controller.panel.isVisible)
    XCTAssertTrue(controller.panel.initialFirstResponder === controller.queryField)
    viewModel.dismiss(.escape)
    XCTAssertFalse(controller.panel.isVisible)
  }

  /// Every view of the given type under the view, the view included.
  private func views<Kind: NSView>(of kind: Kind.Type, in view: NSView) -> [Kind] {
    ((view as? Kind).map { match in [match] } ?? [])
      + view.subviews.flatMap { subview in views(of: kind, in: subview) }
  }

  /// The panel's scroll views shown with legacy scroll bars, the style a
  /// Mac without a trackpad, or with "Show scroll bars: Always", uses, so a
  /// test sees every scroll bar a user can meet whatever this machine's
  /// input devices and settings.
  private func showingScrollBarsAlways(in view: NSView) {
    for scrollView in views(of: NSScrollView.self, in: view) {
      scrollView.scrollerStyle = .legacy
      scrollView.autohidesScrollers = false
      scrollView.tile()
    }
  }

  func testEveryElementHasARoleAndALabelOrValue() async throws {
    let (controller, viewModel) = try await shownWithTwoResults()
    viewModel.setStandingNotices(["Accessibility is not granted"])
    let content = try XCTUnwrap(controller.panel.contentView)
    showingScrollBarsAlways(in: content)
    content.layoutSubtreeIfNeeded()
    let elements = accessibilityElements(in: content)
    XCTAssertFalse(elements.isEmpty)
    for element in elements {
      let role = element.accessibilityRole()
      let label = element.accessibilityLabel() ?? ""
      let value = (element.accessibilityValue() as? String) ?? ""
      XCTAssertNotNil(role, "\(type(of: element)) has no role")
      XCTAssertFalse(
        label.isEmpty && value.isEmpty,
        "\(type(of: element)) with role \(String(describing: role)) is unlabelled")
    }
    XCTAssertEqual(controller.queryField.accessibilityLabel(), "Search")
    XCTAssertEqual(controller.resultsTable.accessibilityLabel(), "Results")
  }

  func testTheResultsScrollBarIsLabelledWhenScrollBarsAreAlwaysShown() async throws {
    let (controller, _) = try await shownWithTwoResults()
    let content = try XCTUnwrap(controller.panel.contentView)
    // Overlay first, then always shown, as when a user changes the setting
    // or plugs in a mouse while the panel exists, whichever this machine
    // started with.
    for scrollView in views(of: NSScrollView.self, in: content) {
      scrollView.scrollerStyle = .overlay
    }
    showingScrollBarsAlways(in: content)
    content.layoutSubtreeIfNeeded()
    let shownScrollers = views(of: NSScroller.self, in: content).filter { scroller in
      scroller.isAccessibilityElement() && !scroller.isHiddenOrHasHiddenAncestor
    }
    XCTAssertFalse(shownScrollers.isEmpty, "no scroll bar was shown with legacy scroll bars")
    for scroller in shownScrollers {
      XCTAssertEqual(scroller.accessibilityRole(), .scrollBar)
      XCTAssertEqual(scroller.accessibilityLabel(), "Results")
    }
  }

  func testEachResultRowReadsItsTitleKindApplicationAndContext() async throws {
    let (controller, viewModel) = try await shownWithTwoResults()
    XCTAssertEqual(controller.resultsTable.numberOfRows, 2)
    let firstRow = try XCTUnwrap(
      controller.resultsTable.view(atColumn: 0, row: 0, makeIfNecessary: true))
    XCTAssertEqual(firstRow.accessibilityLabel(), viewModel.rows[0].accessibilityLabel)
    XCTAssertTrue(firstRow.accessibilityLabel()?.contains("Report") ?? false)
    XCTAssertTrue(firstRow.accessibilityLabel()?.contains("Finder") ?? false)
    XCTAssertEqual(controller.resultsTable.selectedRow, 0)
    viewModel.moveSelection(.down)
    XCTAssertEqual(controller.resultsTable.selectedRow, 1)
  }

  func testEachResultRowShowsTheDaemonsContextLineAsItsDetail() async throws {
    let (controller, viewModel) = try await shownWithTwoResults()
    for index in 0..<2 {
      let rowView = try XCTUnwrap(
        controller.resultsTable.view(atColumn: 0, row: index, makeIfNecessary: true))
      let shown = shownLabels(in: rowView).map(\.stringValue)
      // The daemon's line as it came, with nothing put in front of it.
      XCTAssertEqual(viewModel.rows[index].detail, "Finder · Window · Documents")
      XCTAssertTrue(
        shown.contains(viewModel.rows[index].detail), "row \(index) shows \(shown)")
    }
  }

  /// A browser tab's result, as the daemon answers it.
  static func tab(
    _ identifier: String = "tab-1", title: String = "Inbox", neighbours: String,
    focusable: Focusability = .focusable
  ) throws -> SearchResult {
    let plain = try result(identifier, title: title).thing
    return SearchResult(
      thing: Thing(
        id: plain.id, provider: plain.provider,
        details: ThingDetails(
          title: plain.details.title, kind: plain.details.kind,
          application: plain.details.application, focusable: focusable,
          position: try Position(23))),
      context: try ContextLine("Firefox · Browser tab 24 of 52" + neighbours))
  }

  /// The lines of text a row draws, from the top down.
  private func shownLabels(in rowView: NSView) -> [ResultRowLine] {
    ((rowView as? ResultRowView)?.lines ?? [])
      .sorted { one, other in one.frame.minY > other.frame.minY }
  }

  private func rowView(_ row: Int, of controller: PanelWindowController) throws -> NSView {
    try XCTUnwrap(controller.resultsTable.view(atColumn: 0, row: row, makeIfNecessary: true))
  }

  func testATabsRowShowsItsNeighboursUnderItsDetailLineInItsColours() async throws {
    let neighbours = " · ← Icons: The Front Buttons · → Your Repositories"
    let (controller, viewModel) = try makeController(results: [
      try Self.tab("tab-1", title: "TheScottBot/the-front-buttons", neighbours: neighbours),
      try Self.tab("tab-2", neighbours: neighbours),
      try Self.tab(
        "tab-3", neighbours: neighbours, focusable: .notFocusable(reason: .permissionMissing)),
      try Self.result("thing-1", title: "Report"),
    ])
    await viewModel.summon(by: .link)
    let thyme = PanelStyleSheet(
      theme: try PanelResources.loadBuiltInTheme(.thyme).get().theme, preferences: .none)
    let selected = shownLabels(in: try rowView(0, of: controller))
    XCTAssertEqual(
      selected.map(\.stringValue),
      [
        "TheScottBot/the-front-buttons", "Firefox · Browser tab 24 of 52",
        "\u{200E}← Icons: The Front Buttons · \u{200E}→ Your Repositories",
      ])
    XCTAssertEqual(
      selected.map(\.textColor), [thyme.selectionText, thyme.selectionText, thyme.selectionText])
    XCTAssertEqual(selected.map(\.font), [thyme.titleFont, thyme.detailFont, thyme.detailFont])
    XCTAssertEqual(
      shownLabels(in: try rowView(1, of: controller)).map(\.textColor),
      [thyme.primaryText, thyme.secondaryText, thyme.secondaryText])
    let unavailable = shownLabels(in: try rowView(2, of: controller))
    XCTAssertEqual(
      unavailable.map(\.textColor), [thyme.primaryText, thyme.dimText, thyme.dimText])
    XCTAssertEqual(
      unavailable[1].stringValue,
      "Firefox · Browser tab 24 of 52 · cannot be focused: a permission is missing")
    XCTAssertEqual(shownLabels(in: try rowView(3, of: controller)).count, 2)
  }

  /// Heights no screen's pixels hold, so they are rounded here as Thyme's
  /// 60.5 and 79.5 are on a screen at 100%.
  private func thymeWithARowHeightTheScreenRounds() throws -> PanelStyleSheet {
    var theme = try PanelResources.loadBuiltInTheme(.thyme).get().theme
    theme.layout.rowPitch = 46.3
    return PanelStyleSheet(theme: theme, preferences: .none)
  }

  /// The table's rows as the geometry takes them, with their real heights.
  private func tableRows(
    of controller: PanelWindowController, _ viewModel: PanelViewModel
  ) -> [PanelGeometry.TableRow] {
    viewModel.rows.enumerated().map { index, row in
      PanelGeometry.TableRow(
        tableRowHeight: controller.resultsTable.rect(ofRow: index).height,
        hasNeighbours: row.neighbourLine != nil)
    }
  }

  /// `PanelGeometryTests` holds the rules of placement; this holds the real
  /// views to them, at the heights the real table's rows have.
  func testTheViewsStandWhereTheGeometryPutsThem() async throws {
    let (controller, viewModel) = try makeController(results: [
      try Self.tab(neighbours: " · ← Drafts · → Sent"),
      try Self.result("thing-1", title: "Report"),
    ])
    await viewModel.summon(by: .link)
    viewModel.setStandingNotices(["Accessibility is not granted"])
    let styleSheet = try thymeWithARowHeightTheScreenRounds()
    controller.apply(styleSheet)
    let rows = tableRows(of: controller, viewModel)
    XCTAssertEqual(rows.map(\.hasNeighbours), [true, false])
    for (index, row) in rows.enumerated() {
      let askedFor = styleSheet.geometry.askedForRowHeight(hasNeighbours: row.hasNeighbours)
      XCTAssertNotEqual(row.tableRowHeight, askedFor)
      XCTAssertEqual(row.tableRowHeight, askedFor, accuracy: 0.5)
      let view = try rowView(index, of: controller)
      let expected = styleSheet.geometry.rowFrames(
        tableRowHeight: row.tableRowHeight, rowWidth: view.frame.width,
        hasNeighbours: row.hasNeighbours)
      let lines =
        [expected.title, expected.detail] + (row.hasNeighbours ? [expected.neighbours] : [])
      XCTAssertEqual(shownLabels(in: view).map(\.frame), lines.map(Self.frame), "\(index)")
      let icon = try XCTUnwrap(view as? ResultRowView)
      XCTAssertEqual(icon.iconFrame, Self.frame(expected.icon), "\(index)")
    }
    let panelView = try XCTUnwrap(controller.queryField.superview)
    let notices = try XCTUnwrap(
      panelView.subviews.compactMap { subview in subview as? NSStackView }.first)
    XCTAssertGreaterThan(notices.fittingSize.height, 0)
    let expected = styleSheet.geometry.panelFrames(
      rows: rows, selectedRow: 0, noticesHeight: notices.fittingSize.height)
    XCTAssertEqual(
      controller.panel.frame.size,
      NSSize(width: expected.windowWidth, height: expected.windowHeight))
    XCTAssertEqual(panelView.frame, Self.frame(expected.panel))
    XCTAssertEqual(controller.queryField.frame, Self.frame(expected.query))
    XCTAssertEqual(
      controller.resultsTable.enclosingScrollView?.frame, Self.frame(expected.list))
    XCTAssertEqual(notices.frame, Self.frame(expected.notices))
    XCTAssertTrue(
      panelView.subviews.contains { subview in subview.frame == Self.frame(expected.divider) })
  }

  private static func frame(_ rectangle: PanelRectangle) -> NSRect {
    NSRect(
      x: rectangle.left, y: rectangle.bottom, width: rectangle.width, height: rectangle.height)
  }

  /// Nine results, every other one a tab with neighbours, shown at heights
  /// the screen rounds.
  private func shownWithMixedRows() async throws -> (PanelWindowController, PanelViewModel) {
    let results = try (0..<9).map { index in
      index.isMultiple(of: 2)
        ? try Self.tab("tab-\(index)", neighbours: " · → Sent")
        : try Self.result("thing-\(index)", title: "Report")
    }
    let (controller, viewModel) = try makeController(results: results)
    await viewModel.summon(by: .link)
    controller.apply(try thymeWithARowHeightTheScreenRounds())
    return (controller, viewModel)
  }

  func testTheListEndsWhereARowDoesAndHitTestsByTheRowsOwnHeights() async throws {
    let (controller, viewModel) = try await shownWithMixedRows()
    let table = controller.resultsTable
    let heights = tableRows(of: controller, viewModel).map(\.tableRowHeight)
    XCTAssertEqual(heights[0], 46.3 + 19, accuracy: 0.5)
    XCTAssertEqual(heights[1], 46.3, accuracy: 0.5)
    // Five rows of three lines are 326.5; a sixth of these would pass it.
    let listHeight = try XCTUnwrap(table.enclosingScrollView).frame.height
    XCTAssertEqual(listHeight, heights.prefix(5).reduce(0, +), accuracy: 0.001)
    var top = 0.0
    for (row, height) in heights.enumerated() {
      XCTAssertEqual(table.rect(ofRow: row).minY, top, accuracy: 0.001)
      XCTAssertEqual(table.row(at: NSPoint(x: 40, y: top + 1)), row)
      XCTAssertEqual(table.row(at: NSPoint(x: 40, y: top + height - 1)), row)
      top += height
    }
  }

  func testTheSelectedRowIsWholeAllTheWayDownAndBackUp() async throws {
    let (controller, viewModel) = try await shownWithMixedRows()
    let table = controller.resultsTable
    func checkSelectedRowIsWhole() {
      let row = table.rect(ofRow: table.selectedRow)
      XCTAssertTrue(
        table.visibleRect.insetBy(dx: 0, dy: -0.001).contains(row),
        "\(table.selectedRow): \(row) in \(table.visibleRect)")
    }
    for selected in 1..<9 {
      viewModel.moveSelection(.down)
      XCTAssertEqual(table.selectedRow, selected)
      checkSelectedRowIsWhole()
    }
    XCTAssertEqual(table.visibleRect.maxY, table.rect(ofRow: 8).maxY, accuracy: 0.001)
    for selected in (0..<8).reversed() {
      viewModel.moveSelection(.up)
      XCTAssertEqual(table.selectedRow, selected)
      checkSelectedRowIsWhole()
    }
    XCTAssertEqual(table.visibleRect.minY, 0)
  }

  /// The rows stand on the pixels of whichever screen the panel is on, and
  /// the list and the window follow. One screen shows less of it than two of
  /// different scales.
  func testTheRowsStandOnTheWholePixelsOfEachScreen() async throws {
    let (controller, viewModel) = try await shownWithMixedRows()
    let geometry = try thymeWithARowHeightTheScreenRounds().geometry
    let table = controller.resultsTable
    for screen in NSScreen.screens {
      controller.panel.setFrameOrigin(
        NSPoint(x: screen.frame.midX - 336, y: screen.frame.midY - 200))
      let pixelsPerUnit = controller.panel.backingScaleFactor
      XCTAssertEqual(pixelsPerUnit, screen.backingScaleFactor)
      let rows = tableRows(of: controller, viewModel)
      for row in rows {
        XCTAssertEqual(
          row.tableRowHeight,
          geometry.heightForTable(hasNeighbours: row.hasNeighbours, pixelsPerUnit: pixelsPerUnit),
          accuracy: 0.001)
      }
      XCTAssertEqual(
        try XCTUnwrap(table.enclosingScrollView).frame.height,
        geometry.listHeight(of: rows, selectedRow: 0), accuracy: 0.001)
    }
  }

  /// The window resizing can bring a layout into the middle of a layout, as
  /// when it grows onto a screen of another scale. A theme change stands in
  /// for the screen here, so any Mac shows it.
  func testALayoutAskedForInTheMiddleOfOneIsTheOneThatStands() async throws {
    let (controller, viewModel) = try await shownWithMixedRows()
    var theme = try PanelResources.loadBuiltInTheme(.thyme).get().theme
    theme.layout.rowPitch = 90
    let taller = PanelStyleSheet(theme: theme, preferences: .none)
    theme.layout.visibleRows = 3
    let shorter = PanelStyleSheet(theme: theme, preferences: .none)
    var isAsked = false
    let observer = NotificationCenter.default.addObserver(
      forName: NSWindow.didResizeNotification, object: controller.panel, queue: nil
    ) { _ in
      MainActor.assumeIsolated {
        guard !isAsked else { return }
        isAsked = true
        controller.apply(shorter)
      }
    }
    defer { NotificationCenter.default.removeObserver(observer) }
    controller.apply(taller)
    XCTAssertTrue(isAsked)
    let expected = shorter.geometry.panelFrames(
      rows: tableRows(of: controller, viewModel), selectedRow: viewModel.selectedIndex,
      noticesHeight: 0)
    XCTAssertEqual(controller.panel.frame.height, expected.windowHeight, accuracy: 0.001)
    XCTAssertEqual(
      try XCTUnwrap(controller.resultsTable.enclosingScrollView).frame.height,
      expected.list.height, accuracy: 0.001)
  }

  /// Making every row again for each arrow key took most of the panel's
  /// processor time. Another icon left on a row shows whether it was made
  /// again: the table may hand a row its old view back, and a remake looks at
  /// the icon even where the row says the same.
  func testMovingTheSelectionDrawsOnlyTheTwoRowsItMovesBetween() async throws {
    let (controller, viewModel) = try await shownWithMixedRows()
    func title(_ row: Int) throws -> ResultRowLine {
      try XCTUnwrap(shownLabels(in: try rowView(row, of: controller)).first)
    }
    let selectedColour = try title(0).textColor
    let plainColour = try title(1).textColor
    XCTAssertNotEqual(selectedColour, plainColour)
    func iconCell() throws -> NSImageCell {
      try XCTUnwrap(try rowView(2, of: controller) as? ResultRowView).iconCell
    }
    let mark = NSImage()
    try iconCell().image = mark

    viewModel.moveSelection(.down)
    XCTAssertEqual(try title(0).textColor, plainColour)
    XCTAssertEqual(try title(1).textColor, selectedColour)
    XCTAssertEqual(controller.resultsTable.selectedRow, 1)
    XCTAssertTrue(try iconCell().image === mark, "every row was made again")

    await viewModel.dismiss(.escape)
    await viewModel.summon(by: .link)
    XCTAssertFalse(try iconCell().image === mark, "a summon shows rows from before it")
  }

  /// As many rows as before, for the same Things or in another order, are
  /// still other rows when what they say has changed.
  func testRowsAreMadeAgainWhenOnlyWhatTheySayChanges() async throws {
    let client = FixedClient(results: [
      try Self.result("thing-1", title: "Report"), try Self.result("thing-2", title: "Notes"),
    ])
    let (controller, viewModel) = try makeController(client: client)
    await viewModel.summon(by: .link)
    func shown() throws -> [String] {
      try (0..<2).map { row in
        let view = try rowView(row, of: controller)
        let title = try XCTUnwrap(shownLabels(in: view).first).stringValue
        XCTAssertTrue(try XCTUnwrap(view.accessibilityLabel()).contains(title))
        return title
      }
    }
    XCTAssertEqual(try shown(), ["Report", "Notes"])
    client.results[1] = try Self.result("thing-2", title: "Invoice")
    await viewModel.thingsChanged()
    XCTAssertEqual(try shown(), ["Report", "Invoice"])
    client.results.reverse()
    await viewModel.thingsChanged()
    XCTAssertEqual(try shown(), ["Invoice", "Report"])
  }

  /// The first and last columns, in points, the selection fills in a row of
  /// the bitmap `fromTop` points down.
  private func selectionEnds(
    in bitmap: NSBitmapImageRep, width: Double, fromTop: Double
  ) throws -> (left: Double, right: Double) {
    let scale = Double(bitmap.pixelsWide) / width
    let filled = (0..<bitmap.pixelsWide).filter { column in
      (bitmap.colorAt(x: column, y: Int(fromTop * scale))?.alphaComponent ?? 0) > 0.5
    }
    return (
      Double(try XCTUnwrap(filled.first)) / scale, Double(try XCTUnwrap(filled.last) + 1) / scale
    )
  }

  /// With a mouse attached the scroll bar is always there and takes its
  /// width from the list. The selection ends before it, as rounded and as
  /// far in as on the left, and so does the text, also when the bar comes
  /// while the panel is shown.
  func testTheSelectionAndTheTextEndBeforeAScrollBarThatIsAlwaysShown() async throws {
    let (controller, viewModel) = try await shownWithMixedRows()
    let table = controller.resultsTable
    let scrollView = try XCTUnwrap(table.enclosingScrollView)
    // Laid out without the bar first, so that the bar is what changes.
    scrollView.scrollerStyle = .overlay
    controller.render()
    showingScrollBarsAlways(in: scrollView)
    for drawnAgain in [false, true] {
      if drawnAgain { controller.render() }
      let scroller = try XCTUnwrap(scrollView.verticalScroller)
      XCTAssertGreaterThan(scroller.frame.width, 10)
      let selection = try XCTUnwrap(table.rowView(atRow: 0, makeIfNecessary: true))
      XCTAssertTrue(selection.isSelected)
      let inScrollView = selection.convert(selection.bounds, to: scrollView)
      XCTAssertEqual(inScrollView.maxX, scroller.frame.minX, accuracy: 0.001)
      let width = selection.bounds.width
      let bitmap = try drawn(selection)
      let layout = PanelStyleSheet(
        theme: try PanelResources.loadBuiltInTheme(.thyme).get().theme, preferences: .none
      ).layout
      let inset = layout.selectionInset
      let middle = try selectionEnds(
        in: bitmap, width: width, fromTop: selection.bounds.height / 2)
      XCTAssertEqual(middle.left, inset, accuracy: 0.5)
      XCTAssertEqual(middle.right, width - inset, accuracy: 0.5)
      let topEdge = try selectionEnds(in: bitmap, width: width, fromTop: 1.5)
      XCTAssertGreaterThan(topEdge.left, middle.left + 1, "the left corner is square")
      XCTAssertLessThan(topEdge.right, middle.right - 1, "the right corner is square")
      let row = try rowView(0, of: controller)
      for label in shownLabels(in: row) {
        let labelRight = row.convert(label.frame, to: scrollView).maxX
        XCTAssertEqual(
          labelRight, scroller.frame.minX - layout.paddingHorizontal, accuracy: 0.001)
      }
    }
    XCTAssertEqual(viewModel.selectedIndex, 0)
  }

  /// The row drawn into a bitmap, without its window.
  private func drawn(_ view: NSView) throws -> NSBitmapImageRep {
    let bitmap = try XCTUnwrap(view.bitmapImageRepForCachingDisplay(in: view.bounds))
    view.cacheDisplay(in: view.bounds, to: bitmap)
    return bitmap
  }

  /// The columns, in points, holding ink within a label's frame.
  private func inkColumns(of label: ResultRowLine, in view: NSView) throws -> [Double] {
    let bitmap = try drawn(view)
    let scale = Double(bitmap.pixelsWide) / view.bounds.width
    let rows =
      Int(
        (view.bounds.height - label.frame.maxY) * scale)..<Int(
        (view.bounds.height - label.frame.minY) * scale)
    let columns = Int(label.frame.minX * scale)..<Int(label.frame.maxX * scale)
    return columns.filter { column in
      rows.contains { row in (bitmap.colorAt(x: column, y: row)?.alphaComponent ?? 0) > 0.3 }
    }.map { column in Double(column) / scale }
  }

  /// The neighbours' line is seen, and starts at the text's left with its
  /// arrow even when the only title in it runs from right to left.
  func testTheNeighbourLineIsDrawnFromTheLeftWhicheverWayItsTitleRuns() async throws {
    for title in ["Drafts", "\u{5D0}\u{5D1}\u{5D2}"] {
      let (controller, viewModel) = try makeController(
        results: [
          try Self.result("thing-1", title: "Report"), try Self.tab(neighbours: " · ← \(title)"),
        ])
      await viewModel.summon(by: .link)
      let view = try rowView(1, of: controller)
      view.layoutSubtreeIfNeeded()
      let label = try XCTUnwrap(shownLabels(in: view).last)
      let ink = try inkColumns(of: label, in: view)
      XCTAssertGreaterThan(ink.count, 10, title)
      XCTAssertLessThan(try XCTUnwrap(ink.first), label.frame.minX + 8, title)
      viewModel.dismiss(.escape)
    }
  }

  /// The native label lays its line out with CoreText, asked here where each
  /// part of it stands. The line begins with an arrow, which has no direction
  /// of its own, so a right to left title after it must not give it one.
  func testNeighboursStandLeftAndRightWhicheverWayTheirTitlesRun() async throws {
    let hebrewLeft = "\u{5D0}\u{5D1}\u{5D2}"
    let hebrewRight = "\u{5E9}\u{5EA}"
    for parts in [
      ["←", hebrewLeft, "→", hebrewRight], ["←", hebrewLeft, "→", "Sent"],
      ["←", "Drafts", "→", hebrewRight], ["←", "Drafts", "→", "Sent"],
      ["←", hebrewLeft], ["→", hebrewRight],
    ] {
      let neighbours = stride(from: 0, to: parts.count, by: 2)
        .map { index in " · \(parts[index]) \(parts[index + 1])" }.joined()
      let (controller, viewModel) = try makeController(
        results: [try Self.tab(neighbours: neighbours)])
      await viewModel.summon(by: .link)
      let label = try XCTUnwrap(shownLabels(in: try rowView(0, of: controller)).last)
      XCTAssertEqual(label.stringValue, viewModel.rows[0].neighbourLine)
      let line = CTLineCreateWithAttributedString(label.attributedStringValue)
      let shown = label.stringValue as NSString
      let places = try parts.map { part in
        try XCTUnwrap(Self.middle(of: shown.range(of: part), in: line))
      }
      XCTAssertEqual(places, places.sorted(), "\(parts)")
      viewModel.dismiss(.escape)
    }
  }

  /// The middle of the ink of the line's glyphs for a range of its text.
  private static func middle(of range: NSRange, in line: CTLine) -> CGFloat? {
    let ends = [range.location, range.location + range.length - 1].flatMap { index in
      (CTLineGetGlyphRuns(line) as? [CTRun] ?? []).flatMap { run -> [CGFloat] in
        let count = CTRunGetGlyphCount(run)
        var indices = [CFIndex](repeating: 0, count: count)
        var positions = [CGPoint](repeating: .zero, count: count)
        CTRunGetStringIndices(run, CFRange(), &indices)
        CTRunGetPositions(run, CFRange(), &positions)
        return zip(indices, positions).filter { pair in pair.0 == index }.map(\.1.x)
      }
    }
    guard let first = ends.min(), let last = ends.max() else { return nil }
    return (first + last) / 2
  }

  func testTheResultCountIsAnnouncedAsItChanges() async throws {
    let (controller, viewModel) = try makeController(
      results: [try Self.result("thing-1", title: "Report")])
    await viewModel.summon(by: .link)
    await viewModel.queryChanged(to: "r")
    await viewModel.queryChanged(to: "re")
    // The view model holds its view weakly, so the controller is kept here.
    XCTAssertTrue(controller.panel.isVisible)
    XCTAssertEqual(announcements, ["1 result"])
    XCTAssertEqual(announcements.count, viewModel.announcementCount)
    XCTAssertEqual(announcements.last, viewModel.announcement)
  }

  func testANoticeIsShownAsTextWithAnIconNeverByColourAlone() async throws {
    let (controller, viewModel) = try makeController(results: [])
    await viewModel.summon(by: .link)
    viewModel.setStandingNotices(["Accessibility is not granted"])
    let lines = controller.noticeLines
    XCTAssertEqual(lines.map(\.text), ["Accessibility is not granted"])
    XCTAssertTrue(lines.allSatisfy { line in line.hasIcon })
    viewModel.setStandingNotices([])
    XCTAssertEqual(controller.noticeLines.map(\.text), [])
  }

  func testTypingUpdatesTheQueryAndEscapeDismisses() async throws {
    let (controller, viewModel) = try makeController(results: [])
    await viewModel.summon(by: .link)
    controller.queryField.stringValue = "notes"
    await controller.queryTextChanged()
    XCTAssertEqual(viewModel.query, "notes")
    XCTAssertTrue(
      controller.handleKeyCommand(#selector(NSResponder.cancelOperation(_:))))
    XCTAssertFalse(viewModel.isShown)
  }
}

/// The real window, reported key once shown: a test runner has no active
/// app, so the window is shown but never becomes key. Whether the panel
/// takes focus is tested with a double in `PanelFocusTests`, and on the Mac
/// at the author gate.
@MainActor
final class KeyedWindowSurface: PanelSurface {
  private let window: PanelWindowSurface

  init(_ window: PanelWindowSurface) {
    self.window = window
  }

  var isVisible: Bool { window.isVisible }
  var isKeyWindow: Bool { window.isVisible }
  func present() { window.present() }
  func takeFocus() { window.takeFocus() }
  func hide() { window.hide() }
}

/// A line of a row under the names a text field gives the same facts.
extension ResultRowLine {
  var stringValue: String { text }
  var textColor: NSColor { colour }
  var attributedStringValue: NSAttributedString { attributedText }
}
