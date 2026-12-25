import AppKit
import TfiiProtocol
import XCTest

@testable import TfiiPanelInterface
@testable import TfiiPanelModel

/// The native panel showing 50 results of three lines, the most it is ever
/// given, on the sharpest screen.
@MainActor
private struct FullPanel {
  static let resultCount = 50

  let client: FixedClient
  let controller: PanelWindowController
  let viewModel: PanelViewModel

  init() async throws {
    _ = NSApplication.shared
    client = FixedClient(results: try Self.results(titled: "Page"))
    viewModel = PanelViewModel(client: client, log: PanelLog { _ in })
    let thyme = try PanelResources.loadBuiltInTheme(.thyme).get().theme
    controller = PanelWindowController(
      viewModel: viewModel, styleSheet: PanelStyleSheet(theme: thyme, preferences: .none),
      announce: { _ in },
      makeSurface: { panel, queryField in
        KeyedWindowSurface(
          UnseenWindows.surface(
            panel: panel, firstResponder: queryField,
            pointerLocation: UnseenWindows.sharpestScreenMiddle))
      })
    await viewModel.summon(by: .link)
    await Self.settle()
  }

  static func results(titled title: String) throws -> [SearchResult] {
    try (0..<resultCount).map { index in
      try PanelWindowTests.tab(
        "tab-\(index)", title: "\(title) number \(index) of many",
        neighbours: " · ← Drafts and more · → Sent things")
    }
  }

  /// Lets everything asked for be laid out and drawn.
  static func settle() async {
    try? await Task.sleep(for: .milliseconds(100))
  }

  /// Moves the selection down until the list scrolls with every move.
  func selectWhereTheListScrolls() async {
    for _ in 0..<10 {
      viewModel.moveSelection(.down)
    }
    await Self.settle()
  }

  func closeAndOpen() async {
    viewModel.dismiss(.escape)
    // As the router does after every dismissal.
    controller.releaseWhileHidden()
    await viewModel.summon(by: .link)
  }
}

/// What the panel does for each thing a person does, counted, so that these
/// hold on any machine at any speed (T39).
@MainActor
final class PanelWorkCountTests: UnseenWindowsTestCase {
  private struct Work: Equatable {
    var rowsDrawn: Int
    var framesGiven: Int
  }

  private func work(
    of panel: FullPanel, during action: () async throws -> Void
  ) async throws -> Work {
    let rowsBefore = ResultRowView.drawnCount
    let framesBefore = panel.controller.panel.framesGiven
    try await action()
    await FullPanel.settle()
    return Work(
      rowsDrawn: ResultRowView.drawnCount - rowsBefore,
      framesGiven: panel.controller.panel.framesGiven - framesBefore)
  }

  func testAnArrowKeyDrawsOnlyTheTwoRowsItMovesBetween() async throws {
    let panel = try await FullPanel()
    let withoutScrolling = try await work(of: panel) { panel.viewModel.moveSelection(.down) }
    XCTAssertEqual(withoutScrolling, Work(rowsDrawn: 2, framesGiven: 0))
    await panel.selectWhereTheListScrolls()
    let scrolling = try await work(of: panel) { panel.viewModel.moveSelection(.down) }
    // The row left, and the row scrolled into view, already selected.
    XCTAssertEqual(scrolling, Work(rowsDrawn: 2, framesGiven: 0))
  }

  func testNothingIsDrawnWhenNothingChanged() async throws {
    let panel = try await FullPanel()
    let nothing = Work(rowsDrawn: 0, framesGiven: 0)
    let renderedAgain = try await work(of: panel) { panel.controller.render() }
    XCTAssertEqual(renderedAgain, nothing, "a render with nothing new")
    let sameResults = try await work(of: panel) { await panel.viewModel.queryChanged(to: "p") }
    XCTAssertEqual(sameResults, nothing, "typing that finds the same results")
    let thingsChanged = try await work(of: panel) { await panel.viewModel.thingsChanged() }
    XCTAssertEqual(thingsChanged, nothing, "a change of the Things that finds the same results")
  }

  func testOtherResultsDrawTheRowsInViewOnceAndLeaveTheWindowAlone() async throws {
    let panel = try await FullPanel()
    let table = panel.controller.resultsTable
    let rowsInView = table.rows(in: table.visibleRect).length
    XCTAssertGreaterThan(rowsInView, 0)
    panel.client.results = try FullPanel.results(titled: "Other")
    let otherResults = try await work(of: panel) { await panel.viewModel.queryChanged(to: "o") }
    XCTAssertEqual(otherResults, Work(rowsDrawn: rowsInView, framesGiven: 0))
  }

  func testAHiddenPanelDrawsNothing() async throws {
    let panel = try await FullPanel()
    panel.viewModel.dismiss(.escape)
    await FullPanel.settle()
    let hidden = try await work(of: panel) {
      await panel.viewModel.thingsChanged()
      panel.controller.render()
    }
    XCTAssertEqual(hidden, Work(rowsDrawn: 0, framesGiven: 0))
  }

  func testAnApplicationsIconIsMadeOnceForAllItsRows() async throws {
    let panel = try await FullPanel()
    let first = try XCTUnwrap(RowIcon.image(for: panel.viewModel.rows[0]))
    let last = try XCTUnwrap(RowIcon.image(for: panel.viewModel.rows[49]))
    XCTAssertTrue(first === last, "the icon was fetched again")
    let pixels = try XCTUnwrap(RowIcon.pixels(of: first, side: 16, scale: 2))
    XCTAssertTrue(
      pixels === RowIcon.pixels(of: last, side: 16, scale: 2), "the icon's pixels were made again")
    RowIcon.forgetApplicationIcons()
    let afterwards = try XCTUnwrap(RowIcon.image(for: panel.viewModel.rows[0]))
    XCTAssertNotNil(RowIcon.pixels(of: afterwards, side: 16, scale: 2))
  }

  func testAnApplicationsNewIconIsSeenWhenThePanelIsShownAgain() async throws {
    let panel = try await FullPanel()
    let row = panel.viewModel.rows[0]
    let icon = try XCTUnwrap(RowIcon.image(for: row))
    panel.controller.render()
    XCTAssertTrue(icon === RowIcon.image(for: row))
    await panel.closeAndOpen()
    XCTAssertFalse(icon === RowIcon.image(for: row), "the icon from before was kept")
  }

  func testALineIsKeptOnlyForItsOwnTextFontAndWidth() throws {
    let small = NSFont.systemFont(ofSize: 11)
    let large = NSFont.systemFont(ofSize: 17)
    func line(_ text: String, _ font: NSFont, _ width: Double) -> CTLine {
      ResultRowLine(text: text, font: font, colour: .black).laidOut(width: width)
    }
    let kept = line("Drafts and more", small, 400)
    XCTAssertTrue(kept === line("Drafts and more", small, 400), "the line was laid out again")
    XCTAssertFalse(kept === line("Sent and more", small, 400))
    XCTAssertFalse(kept === line("Drafts and more", large, 400))
    XCTAssertFalse(kept === line("Drafts and more", small, 40))
  }

  func testNoLineIsKeptWhileThePanelIsHidden() async throws {
    let panel = try await FullPanel()
    _ = ResultRowLine(text: "Drafts", font: .systemFont(ofSize: 11), colour: .black)
      .laidOut(width: 400)
    XCTAssertFalse(ResultRowLine.linesKept.isEmpty)
    panel.viewModel.dismiss(.escape)
    panel.controller.releaseWhileHidden()
    XCTAssertTrue(ResultRowLine.linesKept.isEmpty)
  }

  /// A glow without its shape is worked out from the panel's contents at
  /// every frame; one with an old shape stands off the panel.
  func testTheGlowHasThePanelsOutlineAsItsSizeAndThemeChange() async throws {
    let panel = try await FullPanel()
    let layer = try XCTUnwrap(panel.controller.panel.contentView?.subviews.first?.layer)
    func assertOutlined(_ message: String) {
      XCTAssertEqual(
        layer.shadowPath,
        CGPath(
          roundedRect: layer.bounds, cornerWidth: layer.cornerRadius,
          cornerHeight: layer.cornerRadius, transform: nil), message)
    }
    XCTAssertGreaterThan(layer.shadowOpacity, 0)
    assertOutlined("shown")
    let fullHeight = layer.bounds.height
    panel.client.results = Array(panel.client.results.prefix(1))
    await panel.viewModel.thingsChanged()
    XCTAssertLessThan(layer.bounds.height, fullHeight)
    assertOutlined("with fewer results")
    var theme = try PanelResources.loadBuiltInTheme(.thyme).get().theme
    theme.cornerRadius = .specified(20)
    panel.controller.apply(PanelStyleSheet(theme: theme, preferences: .none))
    XCTAssertEqual(layer.cornerRadius, 20)
    assertOutlined("in another theme")
  }

  func testAThemeChangeRestylesThePlaceholderAndAStandingNotice() async throws {
    let panel = try await FullPanel()
    panel.viewModel.setStandingNotices(["A problem"])
    let system = PanelStyleSheet(
      theme: try PanelResources.loadBuiltInTheme(.system).get().theme, preferences: .none)
    let notice = { try XCTUnwrap(panel.controller.noticeStack.arrangedSubviews.first as? NoticeLineView).label.font }
    XCTAssertNotEqual(try notice(), system.detailFont)
    panel.controller.apply(system)
    XCTAssertEqual(try notice(), system.detailFont)
    let placeholder = try XCTUnwrap(panel.controller.queryField.placeholderAttributedString)
    let attributes = placeholder.attributes(at: 0, effectiveRange: nil)
    XCTAssertEqual(attributes[.font] as? NSFont, system.queryFont)
    XCTAssertEqual(attributes[.foregroundColor] as? NSColor, system.secondaryText)
  }

  /// The table highlights nothing itself, so nothing but the row view's own
  /// drawing keeps the highlight where the selection is.
  func testOnlyTheSelectedRowIsHighlightedAsTheSelectionMoves() async throws {
    let panel = try await FullPanel()
    for move in [SelectionMove.down, .down, .last, .up, .first] {
      panel.viewModel.moveSelection(move)
      await FullPanel.settle()
      var highlighted: [Int] = []
      panel.controller.resultsTable.enumerateAvailableRowViews { rowView, row in
        if (rowView as? SelectionRowView)?.highlightColour != nil {
          highlighted.append(row)
        }
      }
      XCTAssertEqual(highlighted, [panel.viewModel.selectedIndex], "after moving \(move)")
    }
  }

  func testTheHighlightTakesAnotherThemesColour() async throws {
    let panel = try await FullPanel()
    let thymes = try highlight(ofFirstRowIn: panel).highlightColour
    let system = try PanelResources.loadBuiltInTheme(.system).get().theme
    panel.controller.apply(PanelStyleSheet(theme: system, preferences: .none))
    await FullPanel.settle()
    let systems = try highlight(ofFirstRowIn: panel).highlightColour
    XCTAssertNotNil(systems)
    XCTAssertNotEqual(systems, thymes)
  }

  /// A row's colours can differ between light and dark. The accent colour of
  /// the Mac running this may not, so what is checked is the drawing.
  func testEveryRowIsDrawnAgainWhenTheAppearanceChanges() async throws {
    let panel = try await FullPanel()
    panel.controller.panel.appearance = NSAppearance(named: .aqua)
    await FullPanel.settle()
    let rowsInView = panel.controller.resultsTable.rows(
      in: panel.controller.resultsTable.visibleRect
    ).length
    let selectedRow = try highlight(ofFirstRowIn: panel)
    let updatesBefore = selectedRow.updateCount
    let changed = try await work(of: panel) {
      panel.controller.panel.appearance = NSAppearance(named: .darkAqua)
    }
    XCTAssertGreaterThan(selectedRow.updateCount, updatesBefore, "the highlight kept its colour")
    XCTAssertGreaterThanOrEqual(changed.rowsDrawn, rowsInView)
  }

  private func highlight(ofFirstRowIn panel: FullPanel) throws -> SelectionRowView {
    try XCTUnwrap(
      panel.controller.resultsTable.rowView(atRow: 0, makeIfNecessary: false) as? SelectionRowView)
  }
}

/// How much of the processor the panel uses for each thing a person does, as
/// instructions, which hardly change with the clock or with what else runs.
/// TESTING.md, Processor budgets, has the figures and how a limit is chosen.
@MainActor
final class PanelCostTests: UnseenWindowsTestCase {
  /// The most an action may cost, in millions of instructions: about one and a
  /// half times what it was measured to cost, never more than the ceiling.
  private struct Budget {
    let debug: Double
    let release: Double

    /// For what should cost nothing: little more than the test's own waiting,
    /// which varies with what the tests before left behind.
    static let nearlyNothing = Budget(debug: 1.5, release: 1.5)

    var limit: Double {
      #if DEBUG
        debug
      #else
        release
      #endif
    }
  }

  /// The instructions this process has retired, or nil where they are not
  /// counted, as on a virtual machine.
  private static func instructionsRetired() -> UInt64? {
    var usage = rusage_info_v4()
    let outcome = withUnsafeMutablePointer(to: &usage) { usagePointer in
      usagePointer.withMemoryRebound(to: rusage_info_t?.self, capacity: 1) { buffer in
        proc_pid_rusage(getpid(), RUSAGE_INFO_V4, buffer)
      }
    }
    guard outcome == 0, usage.ri_instructions > 0 else { return nil }
    return usage.ri_instructions
  }

  /// Fails when the action costs more than its budget. The cost is the median
  /// of several short series, so that one interruption does not decide it, and
  /// each action is given the time to be drawn.
  private func assertCost(
    of actionName: String, within budget: Budget, line: UInt = #line,
    _ action: () async throws -> Void
  ) async throws {
    let seriesCount = 5
    let actionsInSeries = 6
    try await action()
    await FullPanel.settle()
    var costs: [Double] = []
    for _ in 0..<seriesCount {
      guard let before = Self.instructionsRetired() else {
        throw XCTSkip("this machine does not count instructions: \(actionName) not measured")
      }
      for _ in 0..<actionsInSeries {
        try await action()
        try await Task.sleep(for: .milliseconds(20))
      }
      let after = try XCTUnwrap(Self.instructionsRetired())
      costs.append(Double(after - before) / Double(actionsInSeries) / 1_000_000)
    }
    let cost = costs.sorted()[seriesCount / 2]
    let figures = String(format: "%.2f million instructions, budget %.2f", cost, budget.limit)
    print("cost of \(actionName): \(figures)")
    XCTAssertLessThanOrEqual(
      cost, budget.limit,
      """
      \(actionName) costs \(figures). Find what is done again for nothing before \
      raising the budget: products/tfii-panel/TESTING.md, Processor budgets.
      """, line: line)
  }

  func testAnArrowKeyWithinTheRowsInView() async throws {
    let panel = try await FullPanel()
    var movesDown = false
    try await assertCost(
      of: "an arrow key between two rows in view", within: Budget(debug: 4.2, release: 3.9)
    ) {
      movesDown.toggle()
      panel.viewModel.moveSelection(movesDown ? .down : .up)
    }
  }

  func testAnArrowKeyThatScrollsTheList() async throws {
    let panel = try await FullPanel()
    await panel.selectWhereTheListScrolls()
    try await assertCost(
      of: "an arrow key that scrolls the list", within: Budget(debug: 5.8, release: 5.3)
    ) {
      panel.viewModel.moveSelection(.down)
    }
    XCTAssertLessThan(
      try XCTUnwrap(panel.viewModel.selectedIndex), FullPanel.resultCount - 1,
      "the list ended before the measurement did")
  }

  func testARenderWithNothingChanged() async throws {
    let panel = try await FullPanel()
    try await assertCost(
      of: "a render with nothing changed", within: .nearlyNothing
    ) {
      panel.controller.render()
    }
  }

  func testThingsChangedWithTheSameResults() async throws {
    let panel = try await FullPanel()
    try await assertCost(
      of: "things changed, same results", within: .nearlyNothing
    ) {
      await panel.viewModel.thingsChanged()
    }
  }

  func testTypingThatFindsTheSameResults() async throws {
    let panel = try await FullPanel()
    var typedCount = 0
    try await assertCost(
      of: "typing, same results", within: Budget(debug: 6.5, release: 6.4)
    ) {
      typedCount += 1
      await panel.viewModel.queryChanged(to: "p\(typedCount % 7)")
    }
  }

  func testTypingThatFindsOtherResults() async throws {
    let panel = try await FullPanel()
    var typedCount = 0
    // Titles never seen before, so that no line laid out before serves.
    let answers = try (0..<40).map { index in try FullPanel.results(titled: "Search \(index)") }
    try await assertCost(
      of: "typing, other results", within: Budget(debug: 50, release: 19)
    ) {
      typedCount += 1
      panel.client.results = answers[typedCount]
      await panel.viewModel.queryChanged(to: "p\(typedCount % 7)")
    }
  }

  func testDecodingTheDaemonsAnswer() async throws {
    let results = try SearchResultList(try FullPanel.results(titled: "Page"))
    let answer = ProtocolMessage.response(
      .success(id: try RequestId(1), result: .thingsSearch(results: results)))
    let line = Data(try encodeMessageLine(answer).dropLast())
    XCTAssertEqual(try decodeMessageLine(line), answer)
    try await assertCost(
      of: "decoding the daemon's answer", within: Budget(debug: 50, release: 20)
    ) {
      _ = try decodeMessageLine(line)
    }
  }

  func testClosingAndOpening() async throws {
    let panel = try await FullPanel()
    try await assertCost(
      of: "closing and opening", within: Budget(debug: 85, release: 54)
    ) {
      await panel.closeAndOpen()
    }
  }

  func testAnOpenPanelLeftAlone() async throws {
    let panel = try await FullPanel()
    try await assertCost(
      of: "20 ms of an open panel left alone", within: .nearlyNothing
    ) {}
    withExtendedLifetime(panel) {}
  }

  func testAHiddenPanelWhoseThingsChange() async throws {
    let panel = try await FullPanel()
    panel.viewModel.dismiss(.escape)
    try await assertCost(
      of: "things changed while hidden", within: .nearlyNothing
    ) {
      await panel.viewModel.thingsChanged()
      panel.controller.render()
    }
  }
}
