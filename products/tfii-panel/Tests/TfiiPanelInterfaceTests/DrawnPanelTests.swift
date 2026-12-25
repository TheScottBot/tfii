import AppKit
import TfiiPanelCore
import TfiiPanelModel
import TfiiProtocol
import XCTest

@testable import TfiiPanelInterface

/// The drawn panel on macOS (section 13, WD21, WE14): one frame drawn by the
/// Rust renderer from the view model and shown as a layer's contents in a
/// non activating panel, typing taken through NSTextInputClient, fallback
/// fonts found through CoreText, accessibility elements for the field, the
/// count, the list and its rows, and every buffer released on dismissal.
@MainActor
final class DrawnPanelTests: UnseenWindowsTestCase {
  private var announcements: [String] = []

  /// A Finder window result; the application's name, which the daemon's
  /// context line names, varies so a row's detail can be told apart.
  private static func result(
    _ identifier: String, title: String, application: String = "Finder"
  ) throws -> SearchResult {
    let finder = Application(
      bundleIdentifier: try BundleIdentifier("com.apple.finder"),
      displayName: try DisplayName(application))
    let details = ThingDetails(
      title: try Title(title), kind: try Kind("window"), application: finder,
      focusable: .focusable)
    let thing = Thing(
      id: try ThingId(identifier), provider: try ProviderId("macos-windows"), details: details)
    // As the daemon writes it: the application and the kind lead the line.
    return SearchResult(
      thing: thing, context: try ContextLine("\(application) · Window · Documents"))
  }

  /// Titles in every script the panel must draw without empty boxes.
  private static func everyScript() throws -> [SearchResult] {
    [
      try result("latin", title: "Quarterly report, final"),
      try result("cyrillic", title: "Квартальный отчёт"),
      try result("combining", title: "Cafe\u{301} me\u{301}lange"),
      try result("cjk", title: "会议记录 会議の議事録"),
      try result("emoji", title: "Launch \u{1f680} notes \u{2705}"),
      try result("arabic", title: "تقرير الربع السنوي"),
    ]
  }

  private func makeController(
    results: [SearchResult], theme: BuiltInTheme = .thyme
  ) throws -> (DrawnPanelController, PanelViewModel) {
    _ = NSApplication.shared
    announcements = []
    let viewModel = PanelViewModel(client: FixedClient(results: results), log: PanelLog { _ in })
    let loaded = try PanelResources.loadBuiltInTheme(theme).get().theme
    let controller = DrawnPanelController(
      viewModel: viewModel, styleSheet: PanelStyleSheet(theme: loaded, preferences: .none),
      announce: { [unowned self] text in self.announcements.append(text) },
      makeSurface: { panel, firstResponder in
        KeyedWindowSurface(UnseenWindows.surface(panel: panel, firstResponder: firstResponder))
      })
    viewModel.onChange = { [weak controller] _ in controller?.render() }
    return (controller, viewModel)
  }

  func testThePanelIsNonActivatingTakesKeyAndShowsOneFrameAsItsLayer() async throws {
    let (controller, viewModel) = try makeController(results: try Self.everyScript())
    let panel = controller.panel
    XCTAssertTrue(panel.styleMask.contains(.nonactivatingPanel))
    XCTAssertTrue(panel.styleMask.contains(.borderless))
    XCTAssertTrue(panel.canBecomeKey)
    XCTAssertEqual(panel.animationBehavior, .none)
    await viewModel.summon(by: .link)
    XCTAssertTrue(panel.isVisible)
    XCTAssertTrue(panel.firstResponder === controller.panelView)
    let report = try XCTUnwrap(controller.lastReport)
    XCTAssertNotNil(controller.panelView.layer?.contents, "the frame is the layer's contents")
    let scale = panel.backingScaleFactor
    XCTAssertEqual(
      controller.panelView.frame.width * scale, CGFloat(report.width_pixels), accuracy: 0.5)
    XCTAssertEqual(
      controller.panelView.frame.height * scale, CGFloat(report.height_pixels), accuracy: 0.5)
  }

  func testEveryScriptIsDrawnWithNoMissingGlyphBoxesThroughCoreTextsFallbacks() async throws {
    for theme in [BuiltInTheme.thyme, .system] {
      let (controller, viewModel) = try makeController(
        results: try Self.everyScript(), theme: theme)
      await viewModel.summon(by: .link)
      let report = try XCTUnwrap(controller.lastReport, "\(theme)")
      XCTAssertEqual(report.visible_row_count, 6, "\(theme)")
      XCTAssertEqual(report.missing_glyphs, 0, "\(theme) drew empty boxes")
      XCTAssertEqual(report.undrawable_glyphs, 0, "\(theme)")
      XCTAssertEqual(report.unreadable_fallback_fonts, 0, "\(theme)")
      XCTAssertNil(controller.drawingProblem, "\(theme)")
      viewModel.dismiss(.escape)
    }
  }

  func testTypingDeadKeysComposingAndPastingReachTheQuery() async throws {
    let (controller, viewModel) = try makeController(results: [])
    await viewModel.summon(by: .link)
    let view = controller.panelView
    let nowhere = NSRange(location: NSNotFound, length: 0)
    view.insertText("caf", replacementRange: nowhere)
    await view.lastQueryChange?.value
    XCTAssertEqual(viewModel.query, "caf")

    // A dead key: the accent is composed, shown underlined, and not yet in
    // the query.
    view.setMarkedText(
      "\u{b4}", selectedRange: NSRange(location: 1, length: 0),
      replacementRange: nowhere)
    XCTAssertTrue(view.hasMarkedText())
    XCTAssertEqual(view.markedRange(), NSRange(location: 3, length: 1))
    XCTAssertEqual(viewModel.query, "caf")
    view.insertText("\u{e9}", replacementRange: nowhere)
    await view.lastQueryChange?.value
    XCTAssertFalse(view.hasMarkedText())
    XCTAssertEqual(viewModel.query, "caf\u{e9}")

    // An input method's candidate window is placed at the insertion point,
    // on the panel's screen.
    let caret = view.firstRect(
      forCharacterRange: NSRange(location: 4, length: 0),
      actualRange: nil)
    XCTAssertTrue(controller.panel.frame.insetBy(dx: -1, dy: -1).contains(caret.origin))

    // CJK composition replaces its marked text as it goes, then commits.
    view.setMarkedText(
      "にほ", selectedRange: NSRange(location: 2, length: 0),
      replacementRange: nowhere)
    view.setMarkedText(
      "日本", selectedRange: NSRange(location: 2, length: 0),
      replacementRange: nowhere)
    XCTAssertEqual(view.markedRange(), NSRange(location: 4, length: 2))
    view.unmarkText()
    await view.lastQueryChange?.value
    XCTAssertEqual(viewModel.query, "caf\u{e9}日本")

    view.doCommand(by: #selector(NSResponder.deleteBackward(_:)))
    await view.lastQueryChange?.value
    XCTAssertEqual(viewModel.query, "caf\u{e9}日")

    let pasteboard = NSPasteboard(name: NSPasteboard.Name("tfii-drawn-panel-test"))
    pasteboard.clearContents()
    pasteboard.setString(" report\nnotes", forType: .string)
    view.paste(from: pasteboard)
    await view.lastQueryChange?.value
    XCTAssertEqual(viewModel.query, "caf\u{e9}日 report notes", "a line break pastes as a space")

    view.doCommand(by: #selector(NSResponder.cancelOperation(_:)))
    XCTAssertFalse(viewModel.isShown)
    XCTAssertFalse(controller.panel.isVisible)
  }

  func testCommandVPastesAndTheArrowsAndReturnAreTheNativePanelsCommands() async throws {
    let (controller, viewModel) = try makeController(
      results: [try Self.result("one", title: "One"), try Self.result("two", title: "Two")])
    await viewModel.summon(by: .link)
    let view = controller.panelView
    view.doCommand(by: #selector(NSResponder.moveDown(_:)))
    XCTAssertEqual(viewModel.selectedIndex, 1)
    view.doCommand(by: #selector(NSResponder.moveToBeginningOfDocument(_:)))
    XCTAssertEqual(viewModel.selectedIndex, 0)
    XCTAssertEqual(view.pasteboard, .general)
    let pasteboard = NSPasteboard(name: NSPasteboard.Name("tfii-drawn-panel-command-v"))
    pasteboard.clearContents()
    pasteboard.setString("pasted", forType: .string)
    view.pasteboard = pasteboard
    let commandV = try XCTUnwrap(
      NSEvent.keyEvent(
        with: .keyDown, location: .zero, modifierFlags: .command, timestamp: 0,
        windowNumber: controller.panel.windowNumber, context: nil, characters: "v",
        charactersIgnoringModifiers: "v", isARepeat: false, keyCode: 9))
    XCTAssertTrue(view.performKeyEquivalent(with: commandV))
    await view.lastQueryChange?.value
    XCTAssertEqual(viewModel.query, "pasted")
  }

  func testTheFieldTheCountTheListAndItsRowsAreAccessibilityElements() async throws {
    let (controller, viewModel) = try makeController(
      results: [
        try PanelWindowTests.tab(neighbours: " · → Sent"), try Self.result("two", title: "Notes"),
      ])
    await viewModel.summon(by: .link)
    await viewModel.queryChanged(to: "r")
    viewModel.setStandingNotices(["Accessibility is not granted"])
    let view = controller.panelView
    let children = try XCTUnwrap(view.accessibilityChildren() as? [NSAccessibilityElement])
    let field = try XCTUnwrap(
      children.first { element in element.accessibilityRole() == .textField })
    XCTAssertEqual(field.accessibilityLabel(), "Search")
    XCTAssertEqual(field.accessibilityValue() as? String, "r")
    let count = try XCTUnwrap(
      children.first { element in
        element.accessibilityRole() == .staticText
          && (element.accessibilityValue() as? String) == "2 results"
      })
    XCTAssertFalse(count.accessibilityFrame().isEmpty)
    let list = try XCTUnwrap(children.first { element in element.accessibilityRole() == .list })
    XCTAssertEqual(list.accessibilityLabel(), "Results")
    let rows = try XCTUnwrap(list.accessibilityChildren() as? [NSAccessibilityElement])
    XCTAssertEqual(
      rows.map { row in row.accessibilityLabel() }, viewModel.rows.map(\.accessibilityLabel))
    XCTAssertEqual(rows.map { row in row.isAccessibilitySelected() }, [true, false])
    XCTAssertEqual(list.accessibilitySelectedChildren()?.count, 1)
    for row in rows {
      XCTAssertTrue(
        controller.panel.frame.insetBy(dx: -1, dy: -1).intersects(row.accessibilityFrame()))
    }
    // The rows stand one under the other below the notice, each as tall as
    // its own lines. The screen's y runs upwards.
    let report = try XCTUnwrap(controller.lastReport)
    XCTAssertEqual(report.notice_slots, 1)
    let scale = Double(report.width_pixels) / view.frame.width
    var rowTop = list.accessibilityFrame().maxY - report.three_line_row_height / scale
    for (row, height) in zip(rows, [report.three_line_row_height, report.two_line_row_height]) {
      let frame = row.accessibilityFrame()
      XCTAssertEqual(frame.height, height / scale, accuracy: 0.001)
      XCTAssertEqual(frame.maxY, rowTop, accuracy: 0.001)
      rowTop = frame.minY
    }
    let notice = try XCTUnwrap(
      children.first { element in
        (element.accessibilityLabel() ?? "").hasPrefix("Problem: ")
      })
    XCTAssertEqual(notice.accessibilityLabel(), "Problem: Accessibility is not granted")
    XCTAssertTrue(view.isAccessibilityElement() == false, "the view only holds its elements")
  }

  func testEachDrawnRowShowsTheDaemonsContextLineAsItsDetail() async throws {
    let (controller, viewModel) = try makeController(results: [
      try Self.result("first", title: "Report", application: "Finder"),
      try Self.result("second", title: "Notes", application: "Preview"),
    ])
    await viewModel.summon(by: .link)
    await viewModel.queryChanged(to: "r")
    let drawn = controller.content(scale: 1).rows.map(\.detail)
    // The daemon's line as it came, with nothing put in front of it.
    XCTAssertEqual(drawn, ["Finder · Window · Documents", "Preview · Window · Documents"])
    XCTAssertEqual(drawn, viewModel.rows.map(\.detail))
  }

  func testATabsNeighboursAreDrawnUnderItsDetailLine() async throws {
    let (controller, viewModel) = try makeController(results: [
      try PanelWindowTests.tab(
        title: "TheScottBot/the-front-buttons",
        neighbours: " · ← Icons: The Front Buttons · → Your Repositories"),
      try PanelWindowTests.tab("tab-2", neighbours: " · → \u{5D0}\u{5D1}"),
      try Self.result("window", title: "Report"),
    ])
    await viewModel.summon(by: .link)
    let rows = controller.content(scale: 1).rows
    XCTAssertEqual(
      rows.map(\.detail),
      [
        "Firefox · Browser tab 24 of 52", "Firefox · Browser tab 24 of 52",
        "Finder · Window · Documents",
      ])
    XCTAssertEqual(
      rows.map(\.neighbours),
      [
        "\u{200E}← Icons: The Front Buttons · \u{200E}→ Your Repositories",
        "\u{200E}→ \u{5D0}\u{5D1}", "",
      ])
  }

  /// AppKit's line for the bundled font is a hair above these whole numbers,
  /// where the drawn panel's renderer has them exactly.
  func testADetailLineOfAWholeNumberOfUnitsIsNotRoundedUp() throws {
    var theme = try PanelResources.loadBuiltInTheme(.thyme).get().theme
    for (size, line) in [(25.0, 33.0), (50.0, 66.0)] {
      theme.fonts.detailSize = .specified(size)
      let styleSheet = PanelStyleSheet(theme: theme, preferences: .none)
      XCTAssertEqual(styleSheet.geometry.detailLineStep, line)
    }
  }

  /// Both presentations' rows are as tall in both built in themes, and as
  /// many show from the top, whichever of them have neighbours.
  func testTheRowsAreTheNativePanelsInEachBuiltInTheme() async throws {
    for theme in [BuiltInTheme.thyme, .system] {
      let geometry = PanelStyleSheet(
        theme: try PanelResources.loadBuiltInTheme(theme).get().theme, preferences: .none
      ).geometry
      for tabsBeforeWindows in [0, 1, 2, 5, 9] {
        let results = try (0..<9).map { index in
          index < tabsBeforeWindows
            ? try PanelWindowTests.tab("tab-\(index)", neighbours: " · → Sent")
            : try Self.result("window-\(index)", title: "Report")
        }
        let (controller, viewModel) = try makeController(results: results, theme: theme)
        await viewModel.summon(by: .link)
        let report = try XCTUnwrap(controller.lastReport)
        let scale = Double(report.width_pixels) / controller.panelView.frame.width
        // The renderer draws at the heights asked for; only AppKit rounds.
        let threeLines = geometry.askedForRowHeight(hasNeighbours: true)
        XCTAssertEqual(
          report.two_line_row_height / scale, geometry.askedForRowHeight(hasNeighbours: false),
          accuracy: 0.001, "\(theme)")
        XCTAssertEqual(
          report.three_line_row_height / scale, threeLines, accuracy: 0.001, "\(theme)")
        XCTAssertEqual(
          report.list.height / scale, 5 * threeLines, accuracy: 0.001, "\(theme)")
        let rows = viewModel.rows.map { row in
          PanelGeometry.TableRow(tableRowHeight: 0, hasNeighbours: row.neighbourLine != nil)
        }
        XCTAssertEqual(
          report.visible_row_count, geometry.restingRowCount(of: rows),
          "\(theme) with \(tabsBeforeWindows) tabs")
        viewModel.dismiss(.escape)
      }
    }
  }

  func testAClickSelectsTheRowUnderItWhateverTheHeightsAboveIt() async throws {
    let (controller, viewModel) = try makeController(
      results: try (0..<9).map { index in
        try PanelWindowTests.tab("tab-\(index)", neighbours: index == 5 ? "" : " · → Sent")
      })
    await viewModel.summon(by: .link)
    viewModel.moveSelection(.last)
    let report = try XCTUnwrap(controller.lastReport)
    XCTAssertEqual(report.first_visible_row, 4, "scrolled by whole rows")
    XCTAssertEqual(report.visible_row_count, 5)
    let scale = Double(report.width_pixels) / controller.panelView.frame.width
    let two = report.two_line_row_height
    let three = report.three_line_row_height
    func click(atPixel fromListTop: Double) throws {
      let place = NSPoint(
        x: report.row_text_left / scale, y: (report.list.top + fromListTop) / scale)
      let click = try XCTUnwrap(
        NSEvent.mouseEvent(
          with: .leftMouseDown, location: controller.panelView.convert(place, to: nil),
          modifierFlags: [], timestamp: 0, windowNumber: controller.panel.windowNumber,
          context: nil, eventNumber: 0, clickCount: 1, pressure: 1))
      controller.panelView.mouseDown(with: click)
    }
    // From the bottom up, just inside each row's top and bottom, so nothing
    // scrolls between the clicks.
    let heights = [three, two, three, three, three]
    for visibleRow in heights.indices.reversed() {
      let top = heights.prefix(visibleRow).reduce(0, +)
      for place in [top + 2, top + heights[visibleRow] - 2] {
        try click(atPixel: place)
        XCTAssertEqual(viewModel.selectedIndex, 4 + visibleRow)
      }
    }
    try click(atPixel: heights.reduce(0, +) + 2)
    XCTAssertEqual(viewModel.selectedIndex, 4, "a click below the rows selects none")
  }

  func testTheCountAndTheSelectedRowAreAnnounced() async throws {
    let (controller, viewModel) = try makeController(
      results: [try Self.result("one", title: "Report"), try Self.result("two", title: "Notes")])
    await viewModel.summon(by: .link)
    XCTAssertTrue(announcements.contains("2 results"))
    controller.panelView.doCommand(by: #selector(NSResponder.moveDown(_:)))
    XCTAssertEqual(announcements.last, viewModel.rows[1].accessibilityLabel)
  }

  func testDismissingReleasesEveryBufferAndTheNextSummonDrawsAgain() async throws {
    let (controller, viewModel) = try makeController(results: try Self.everyScript())
    await viewModel.summon(by: .link)
    XCTAssertGreaterThan(controller.heldBytes, 0)
    viewModel.dismiss(.escape)
    XCTAssertEqual(controller.heldBytes, 0, "buffers are kept only while shown")
    XCTAssertNil(controller.panelView.layer?.contents)
    await viewModel.summon(by: .link)
    XCTAssertNotNil(controller.panelView.layer?.contents)
    XCTAssertGreaterThan(controller.heldBytes, 0)
  }
}

/// A presenter double counting what it was asked.
@MainActor
final class RecordingPresenter: PanelPresenter {
  var renders = 0
  var releases = 0
  var presentationProblem: String?

  func render() { renders += 1 }
  func releaseWhileHidden() { releases += 1 }
}

/// The setting takes effect at the next summon: the style is chosen when the
/// panel is summoned and kept until it is dismissed.
@MainActor
final class PanelPresenterRouterTests: UnseenWindowsTestCase {
  private var chosen = PanelStyle.drawn

  func testTheStyleIsChosenAtSummonAndKeptUntilDismissal() async throws {
    let viewModel = PanelViewModel(client: FixedClient(results: []), log: PanelLog { _ in })
    let native = RecordingPresenter()
    let drawn = RecordingPresenter()
    chosen = .drawn
    let router = PanelPresenterRouter(
      viewModel: viewModel, native: native, drawn: drawn,
      chooseStyle: { [unowned self] in self.chosen })
    await viewModel.summon(by: .link)
    XCTAssertEqual(router.activeStyle, .drawn)
    XCTAssertGreaterThan(drawn.renders, 0)
    XCTAssertEqual(native.renders, 0)

    chosen = .native
    await viewModel.queryChanged(to: "still drawn")
    XCTAssertEqual(router.activeStyle, .drawn, "a change waits for the next summon")
    XCTAssertEqual(native.renders, 0)

    viewModel.dismiss(.escape)
    XCTAssertNil(router.activeStyle)
    XCTAssertEqual(drawn.releases, 1, "the drawn panel's buffers go when it is hidden")
    await viewModel.summon(by: .link)
    XCTAssertEqual(router.activeStyle, .native)
    XCTAssertGreaterThan(native.renders, 0)
  }

  func testADrawnPanelThatCannotDrawIsReplacedByTheNativePanelAtOnce() async throws {
    let viewModel = PanelViewModel(client: FixedClient(results: []), log: PanelLog { _ in })
    let native = RecordingPresenter()
    let drawn = RecordingPresenter()
    drawn.presentationProblem = "The drawn panel could not be drawn: a text is too long"
    var reported: [String] = []
    let router = PanelPresenterRouter(
      viewModel: viewModel, native: native, drawn: drawn, chooseStyle: { .drawn },
      reportProblem: { problem in reported.append(problem) })
    await viewModel.summon(by: .link)
    XCTAssertEqual(router.activeStyle, .native)
    XCTAssertGreaterThan(native.renders, 0, "the person still gets a panel")
    XCTAssertEqual(drawn.releases, 1, "the drawn panel is hidden and its buffers released")
    XCTAssertEqual(reported, [drawn.presentationProblem])
  }
}

/// A surface that writes down when it is shown and hidden, in one log
/// shared by both panels, so the order of the two can be checked.
@MainActor
final class LoggingSurface: PanelSurface {
  private let window: PanelWindowSurface
  private let name: String
  private let log: (String) -> Void

  init(_ window: PanelWindowSurface, name: String, log: @escaping (String) -> Void) {
    self.window = window
    self.name = name
    self.log = log
  }

  var isVisible: Bool { window.isVisible }
  var isKeyWindow: Bool { window.isVisible }
  func present() {
    log("\(name) shown")
    window.present()
  }
  func takeFocus() { window.takeFocus() }
  func hide() {
    log("\(name) hidden")
    window.hide()
  }
}

/// The drawn panel never vanishes: a query past the protocol's bound is
/// refused with the native panel's notice, and a frame refused for any
/// reason brings the native panel up before the drawn one goes.
@MainActor
final class DrawnPanelFallbackTests: UnseenWindowsTestCase {
  private var surfaceLog: [String] = []
  private var reported: [String] = []
  private let recorder = LogRecorder()

  private func makePanels() throws -> (
    PanelPresenterRouter, DrawnPanelController, PanelWindowController, PanelViewModel
  ) {
    _ = NSApplication.shared
    surfaceLog = []
    reported = []
    let viewModel = PanelViewModel(client: FixedClient(results: []), log: PanelLog { _ in })
    let theme = try PanelResources.loadBuiltInTheme(.thyme).get().theme
    let styleSheet = PanelStyleSheet(theme: theme, preferences: .none)
    let native = PanelWindowController(
      viewModel: viewModel, styleSheet: styleSheet, announce: { _ in },
      makeSurface: { [unowned self] panel, queryField in
        LoggingSurface(
          UnseenWindows.surface(panel: panel, queryField: queryField), name: "native",
          log: { entry in self.surfaceLog.append(entry) })
      }, observesViewModel: false)
    let recorder = recorder
    let drawn = DrawnPanelController(
      viewModel: viewModel, styleSheet: styleSheet, announce: { _ in },
      makeSurface: { [unowned self] panel, firstResponder in
        LoggingSurface(
          UnseenWindows.surface(panel: panel, firstResponder: firstResponder), name: "drawn",
          log: { entry in self.surfaceLog.append(entry) })
      }, log: PanelLog { line in recorder.record(line) })
    let router = PanelPresenterRouter(
      viewModel: viewModel, native: native, drawn: drawn, chooseStyle: { .drawn },
      reportProblem: { [unowned self] problem in self.reported.append(problem) })
    return (router, drawn, native, viewModel)
  }

  func testPastingPastTheQueryBoundIsRefusedWithTheNativePanelsNotice() async throws {
    let (router, drawn, _, viewModel) = try makePanels()
    await viewModel.summon(by: .link)
    drawn.panelView.insertText("report", replacementRange: NSRange(location: NSNotFound, length: 0))
    await drawn.panelView.lastQueryChange?.value
    let pasteboard = NSPasteboard(name: NSPasteboard.Name("tfii-drawn-panel-long-paste"))
    pasteboard.clearContents()
    pasteboard.setString(String(repeating: "a", count: 2_100), forType: .string)
    drawn.panelView.paste(from: pasteboard)
    await drawn.panelView.lastQueryChange?.value
    XCTAssertTrue(viewModel.isShown, "the panel stays")
    XCTAssertEqual(router.activeStyle, .drawn)
    XCTAssertTrue(drawn.panel.isVisible)
    XCTAssertEqual(viewModel.notice, .queryTooLong(maximumCharacters: Query.maximumLength))
    XCTAssertEqual(viewModel.query, "report", "the paste is refused whole, not cut")
    XCTAssertNil(drawn.drawingProblem)
    XCTAssertEqual(reported, [])

    // Composing past the bound is refused the same way.
    drawn.panelView.setMarkedText(
      String(repeating: "\u{3042}", count: 600), selectedRange: NSRange(location: 0, length: 0),
      replacementRange: NSRange(location: NSNotFound, length: 0))
    XCTAssertFalse(drawn.panelView.hasMarkedText())
    XCTAssertTrue(drawn.panel.isVisible)

    // Text within the bound is taken again, and the notice goes.
    drawn.panelView.insertText("s", replacementRange: NSRange(location: NSNotFound, length: 0))
    await drawn.panelView.lastQueryChange?.value
    XCTAssertEqual(viewModel.query, "reports")
    XCTAssertNil(viewModel.notice)
  }

  func testARefusedFrameBringsUpTheNativePanelBeforeTheDrawnPanelGoes() async throws {
    let (router, drawn, native, viewModel) = try makePanels()
    await viewModel.summon(by: .link)
    XCTAssertEqual(router.activeStyle, .drawn)
    XCTAssertTrue(drawn.panel.isVisible)
    surfaceLog = []

    // A notice past the renderer's bound: the native panel shows it.
    viewModel.setStandingNotices([String(repeating: "x", count: 5_000)])
    XCTAssertEqual(router.activeStyle, .native)
    XCTAssertTrue(viewModel.isShown, "a draw failure never dismisses the panel")
    XCTAssertTrue(native.panel.isVisible)
    XCTAssertFalse(drawn.panel.isVisible)
    XCTAssertEqual(surfaceLog, ["native shown", "drawn hidden"])
    XCTAssertEqual(reported.count, 1)
    XCTAssertTrue(reported.first?.contains("a text is too long") == true)
    XCTAssertEqual(
      recorder.lines.filter { line in line.event == "drawn_panel_failed" },
      [PanelLogLine(event: "drawn_panel_failed", fields: ["reason": "text_too_long"])],
      "logged by its category, not its text")

    // The drawn panel losing key as it goes is not the person leaving.
    drawn.windowDidResignKey(Notification(name: NSWindow.didResignKeyNotification))
    XCTAssertTrue(viewModel.isShown)
  }
}

/// An input method's replacement range is honoured while composing, as a
/// reconversion of text already typed asks.
@MainActor
final class DrawnPanelReplacementRangeTests: UnseenWindowsTestCase {
  /// A drawn panel summoned in Thyme, with no results.
  private func summonedPanel() async throws -> (PanelViewModel, DrawnPanelController) {
    _ = NSApplication.shared
    let viewModel = PanelViewModel(client: FixedClient(results: []), log: PanelLog { _ in })
    let theme = try PanelResources.loadBuiltInTheme(.thyme).get().theme
    let controller = DrawnPanelController(
      viewModel: viewModel, styleSheet: PanelStyleSheet(theme: theme, preferences: .none),
      announce: { _ in },
      makeSurface: { panel, firstResponder in
        KeyedWindowSurface(UnseenWindows.surface(panel: panel, firstResponder: firstResponder))
      })
    viewModel.onChange = { [weak controller] _ in controller?.render() }
    await viewModel.summon(by: .link)
    return (viewModel, controller)
  }

  private let nowhere = NSRange(location: NSNotFound, length: 0)

  func testComposingAndCommittingReplaceTheRangeTheInputMethodNames() async throws {
    let (viewModel, controller) = try await summonedPanel()
    let view = controller.panelView
    view.insertText("notes にほん", replacementRange: nowhere)
    await view.lastQueryChange?.value

    // Reconversion: the last word, already typed, becomes the composition.
    view.setMarkedText(
      "日本", selectedRange: NSRange(location: 2, length: 0),
      replacementRange: NSRange(location: 6, length: 3))
    XCTAssertEqual(view.markedRange(), NSRange(location: 6, length: 2))
    XCTAssertEqual(
      view.attributedSubstring(forProposedRange: NSRange(location: 0, length: 8), actualRange: nil)?
        .string, "notes 日本")
    view.insertText("日本", replacementRange: NSRange(location: 6, length: 2))
    await view.lastQueryChange?.value
    XCTAssertFalse(view.hasMarkedText())
    XCTAssertEqual(viewModel.query, "notes 日本", "replaced, not appended")

    // A composition replacing a word before the end keeps what follows it.
    view.setMarkedText(
      "ノート", selectedRange: NSRange(location: 3, length: 0),
      replacementRange: NSRange(location: 0, length: 5))
    view.unmarkText()
    await view.lastQueryChange?.value
    XCTAssertEqual(viewModel.query, "ノート 日本")
  }

  /// A range that splits a character made of more than one UTF-16 unit is
  /// widened to whole characters, so no lone surrogate is left behind: an
  /// empty range moves to the start of the character it falls within.
  func testARangeSplittingACharacterReplacesWholeCharacters() async throws {
    let (viewModel, controller) = try await summonedPanel()
    let view = controller.panelView
    view.insertText("😀abc", replacementRange: nowhere)
    await view.lastQueryChange?.value

    view.insertText("Q", replacementRange: NSRange(location: 1, length: 0))
    await view.lastQueryChange?.value
    XCTAssertEqual(viewModel.query, "Q😀abc")

    // Dictation replacing a range that ends within the emoji.
    view.insertText("R", replacementRange: NSRange(location: 0, length: 2))
    await view.lastQueryChange?.value
    XCTAssertEqual(viewModel.query, "Rabc")

    // A flag is two scalars of two units each, one composed sequence.
    view.insertText("🇬🇧", replacementRange: NSRange(location: 1, length: 0))
    await view.lastQueryChange?.value
    XCTAssertEqual(viewModel.query, "R🇬🇧abc")
    view.insertText("T", replacementRange: NSRange(location: 2, length: 3))
    await view.lastQueryChange?.value
    XCTAssertEqual(viewModel.query, "RTabc")
    XCTAssertFalse(viewModel.query.unicodeScalars.contains("\u{FFFD}"))
  }

  /// Reconverting a word within the query puts the caret, and so the input
  /// method's candidate window, at the end of the word, where it would be
  /// composing that word at the end of the query, not at the query's end.
  func testAReconvertedWordWithinTheQueryHasTheCandidateWindowAtTheWord() async throws {
    let (viewModel, controller) = try await summonedPanel()
    let view = controller.panelView
    func candidateWindow() -> NSRect {
      view.firstRect(forCharacterRange: view.markedRange(), actualRange: nil)
    }
    view.insertText("abc ", replacementRange: nowhere)
    await view.lastQueryChange?.value
    view.setMarkedText(
      "def", selectedRange: NSRange(location: 3, length: 0), replacementRange: nowhere)
    let composingAtTheEnd = candidateWindow()
    view.unmarkText()
    await view.lastQueryChange?.value
    view.insertText(" ghi", replacementRange: nowhere)
    await view.lastQueryChange?.value
    XCTAssertEqual(viewModel.query, "abc def ghi")

    view.setMarkedText(
      "def", selectedRange: NSRange(location: 3, length: 0),
      replacementRange: NSRange(location: 4, length: 3))
    let reconverting = candidateWindow()
    XCTAssertEqual(reconverting.minX, composingAtTheEnd.minX, accuracy: 0.5)
    view.unmarkText()
    await view.lastQueryChange?.value
    XCTAssertEqual(viewModel.query, "abc def ghi")
    let atTheEnd = candidateWindow()
    XCTAssertGreaterThan(atTheEnd.minX, reconverting.minX + 20, "the caret was at the word")
  }

  /// A reconversion whose range splits a character composes over whole
  /// characters, and committing it leaves no lone surrogate.
  func testAMarkedRangeSplittingACharacterCoversWholeCharacters() async throws {
    let (viewModel, controller) = try await summonedPanel()
    let view = controller.panelView
    view.insertText("a😀b", replacementRange: nowhere)
    await view.lastQueryChange?.value
    view.setMarkedText(
      "x", selectedRange: NSRange(location: 1, length: 0),
      replacementRange: NSRange(location: 2, length: 2))
    XCTAssertEqual(view.markedRange(), NSRange(location: 1, length: 1))
    view.unmarkText()
    await view.lastQueryChange?.value
    XCTAssertEqual(viewModel.query, "ax")
  }
}

/// Log lines kept for a test to read, from whichever thread wrote them.
final class LogRecorder: @unchecked Sendable {
  private let lock = NSLock()
  private var recorded: [PanelLogLine] = []

  func record(_ line: PanelLogLine) {
    lock.lock()
    recorded.append(line)
    lock.unlock()
  }

  var lines: [PanelLogLine] {
    lock.lock()
    defer { lock.unlock() }
    return recorded
  }
}
