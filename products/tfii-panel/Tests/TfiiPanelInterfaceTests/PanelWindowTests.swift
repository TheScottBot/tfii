import AppKit
import TfiiPanelCore
import TfiiPanelInterface
import TfiiPanelModel
import TfiiProtocol
import XCTest

/// A client answering every search with the same results and every focus
/// as the test sets.
final class FixedClient: PanelDaemonClient, @unchecked Sendable {
  let results: [SearchResult]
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

  private static func result(_ identifier: String, title: String) throws -> SearchResult {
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

  private func makeController(results: [SearchResult]) throws -> (
    PanelWindowController, PanelViewModel
  ) {
    _ = NSApplication.shared
    announcements = []
    let viewModel = PanelViewModel(client: FixedClient(results: results), log: PanelLog { _ in })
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
      let shown = views(of: NSTextField.self, in: rowView).map(\.stringValue)
      // The daemon's line as it came, with nothing put in front of it.
      XCTAssertEqual(viewModel.rows[index].detail, "Finder · Window · Documents")
      XCTAssertTrue(
        shown.contains(viewModel.rows[index].detail), "row \(index) shows \(shown)")
    }
  }

  /// The native label lays its line out with CoreText, asked here where each
  /// part of it stands.
  func testNeighboursStandLeftAndRightWhicheverWayTheirTitlesRun() async throws {
    let hebrewLeft = "\u{5D0}\u{5D1}\u{5D2}"
    let hebrewRight = "\u{5E9}\u{5EA}"
    for (left, right) in [
      (hebrewLeft, hebrewRight), (hebrewLeft, "Sent"), ("Drafts", hebrewRight),
      ("Drafts", "Sent"),
    ] {
      let plain = try Self.result("thing-1", title: "Inbox")
      let (controller, viewModel) = try makeController(results: [
        SearchResult(
          thing: plain.thing,
          context: try ContextLine("Firefox · Browser tab 2/3 · ← \(left) · → \(right)"))
      ])
      await viewModel.summon(by: .link)
      let rowView = try XCTUnwrap(
        controller.resultsTable.view(atColumn: 0, row: 0, makeIfNecessary: true))
      let label = try XCTUnwrap(
        views(of: NSTextField.self, in: rowView).first { field in
          field.stringValue == viewModel.rows[0].detail
        })
      let line = CTLineCreateWithAttributedString(label.attributedStringValue)
      let shown = label.stringValue as NSString
      let places = try ["←", left, "→", right].map { part in
        try XCTUnwrap(Self.middle(of: shown.range(of: part), in: line))
      }
      XCTAssertEqual(places, places.sorted(), "\(left) then \(right)")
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
