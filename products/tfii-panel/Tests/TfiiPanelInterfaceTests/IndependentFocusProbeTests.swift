// Independent probes (test-T9, second round) of the controller's focus
// decision, through dev-T9's window double: a key status that arrives after
// the request, a failure that arrives while the panel has no focus, and the
// trigger on a shown panel without focus.

import AppKit
import TfiiPanelCore
import TfiiPanelInterface
import TfiiPanelModel
import TfiiProtocol
import XCTest

@MainActor
final class IndependentFocusProbeTests: UnseenWindowsTestCase {
  /// The controller over the double, in the default theme.
  private func makeController(surface: PanelSurfaceDouble, client: any PanelDaemonClient) throws
    -> (PanelWindowController, PanelViewModel)
  {
    _ = NSApplication.shared
    let theme = try PanelResources.loadBuiltInTheme(.thyme).get().theme
    let model = PanelViewModel(client: client, log: PanelLog { _ in })
    return (
      PanelWindowController(
        viewModel: model, styleSheet: PanelStyleSheet(theme: theme, preferences: .none),
        announce: { _ in }, makeSurface: { _, _ in surface }),
      model
    )
  }

  /// One focusable window, as the macOS provider reports it.
  static func reportResult() throws -> SearchResult {
    SearchResult(
      thing: Thing(
        id: try ThingId("thing-1"), provider: try ProviderId("macos-windows"),
        details: ThingDetails(
          title: try Title("Report"), kind: try Kind("window"),
          application: Application(
            bundleIdentifier: try BundleIdentifier("com.apple.finder"),
            displayName: try DisplayName("Finder")),
          focusable: .focusable)),
      context: try ContextLine("Documents"))
  }

  /// Summons by the link a panel that cannot take focus, over `client`.
  private func summonedWithoutFocus(_ client: any PanelDaemonClient) async throws -> (
    PanelSurfaceDouble, PanelWindowController, PanelViewModel
  ) {
    let surface = PanelSurfaceDouble()
    surface.becomesKeyWhenAsked = false
    let (controller, viewModel) = try makeController(surface: surface, client: client)
    await viewModel.summon(by: .link)
    XCTAssertEqual(viewModel.notice, .panelNotFocused)
    return (surface, controller, viewModel)
  }

  /// The window becomes key on its own, as after the person clicks it.
  private func becomesKey(_ surface: PanelSurfaceDouble, _ controller: PanelWindowController) {
    surface.isKeyWindow = true
    controller.windowDidBecomeKey(Foundation.Notification(name: NSWindow.didBecomeKeyNotification))
  }

  // MARK: Fix 4, a failure held behind the missing focus

  func testAFailureHeldWhileUnfocusedIsShownOnceFocusIsTaken() async throws {
    let (surface, controller, viewModel) = try await summonedWithoutFocus(TimedOutSearchClient())
    becomesKey(surface, controller)
    XCTAssertEqual(
      viewModel.notice, .daemonCallFailed(explanation: DaemonCallFailure.timedOut.explanation))
    XCTAssertEqual(controller.noticeLines.map(\.text), [viewModel.notice?.text])
  }

  func testAHeldFailureIsOverOnceALaterSearchSucceeds() async throws {
    let client = SwitchingClient(results: [try Self.reportResult()])
    let (surface, controller, viewModel) = try await summonedWithoutFocus(client)
    client.searchesSucceed = true
    await viewModel.queryChanged(to: "rep")
    XCTAssertEqual(viewModel.notice, .panelNotFocused)
    becomesKey(surface, controller)
    XCTAssertNil(viewModel.notice, "a failure that is over came back")
    XCTAssertEqual(viewModel.rows.count, 1)
  }

  func testAFocusFailureWhileUnfocusedWaitsAndIsShownAfter() async throws {
    let client = SwitchingClient(results: [try Self.reportResult()])
    client.searchesSucceed = true
    client.focusAnswer = .success(.failed(reason: .applicationNotActivated, detail: nil))
    let (surface, controller, viewModel) = try await summonedWithoutFocus(client)
    await viewModel.confirm()
    XCTAssertEqual(viewModel.notice, .panelNotFocused)
    becomesKey(surface, controller)
    XCTAssertEqual(viewModel.notice, .focusFailed(reason: .applicationNotActivated, detail: nil))
  }

  func testAHeldFailureDoesNotOutliveADismissal() async throws {
    let client = SwitchingClient(results: [])
    let (surface, controller, viewModel) = try await summonedWithoutFocus(client)
    viewModel.dismiss(.escape)
    client.searchesSucceed = true
    surface.becomesKeyWhenAsked = true
    await viewModel.summon(by: .link)
    XCTAssertNil(viewModel.notice)
    becomesKey(surface, controller)
    XCTAssertNil(viewModel.notice, "a failure from the last summon came back")
  }

  func testLosingFocusAgainHoldsTheShownFailureAndBringsItBack() async throws {
    let (surface, controller, viewModel) = try await summonedWithoutFocus(TimedOutSearchClient())
    becomesKey(surface, controller)
    let failure = viewModel.notice
    surface.isKeyWindow = false
    await viewModel.summon(by: .link)
    XCTAssertEqual(viewModel.notice, .panelNotFocused)
    becomesKey(surface, controller)
    XCTAssertEqual(viewModel.notice, failure)
  }

  func testAKeyStatusThatArrivesLateWithdrawsTheNotice() async throws {
    let surface = PanelSurfaceDouble()
    surface.becomesKeyWhenAsked = false
    let (controller, viewModel) = try makeController(
      surface: surface, client: FixedClient(results: []))
    await viewModel.summon(by: .link)
    XCTAssertEqual(viewModel.notice, .panelNotFocused)
    surface.isKeyWindow = true
    controller.windowDidBecomeKey(Foundation.Notification(name: NSWindow.didBecomeKeyNotification))
    XCTAssertNil(viewModel.notice)
    XCTAssertEqual(controller.noticeLines, [])
  }

  /// Suggestion: the panel has one notice; a search failure while the panel
  /// has no focus replaces the notice that it has none, though it still
  /// has none.
  func testASearchFailureWhileUnfocusedStillSaysThePanelHasNoFocus() async throws {
    let surface = PanelSurfaceDouble()
    surface.becomesKeyWhenAsked = false
    let client = TimedOutSearchClient()
    let (controller, viewModel) = try makeController(surface: surface, client: client)
    await viewModel.summon(by: .link)
    XCTAssertTrue(
      controller.noticeLines.map(\.text).contains(PanelNotice.panelNotFocused.text),
      "the panel no longer says it has no focus")
  }

  func testTheTriggerOnAShownPanelWithoutFocusDismissesItWithoutAskingForFocus() async throws {
    let surface = PanelSurfaceDouble()
    let (controller, viewModel) = try makeController(
      surface: surface, client: FixedClient(results: []))
    await viewModel.summon(by: .trigger)
    surface.isKeyWindow = false
    await viewModel.summon(by: .trigger)
    XCTAssertFalse(viewModel.isShown)
    XCTAssertEqual(surface.hides, 1)
    XCTAssertEqual(surface.focusRequests, 0)
    withExtendedLifetime(controller) {}
  }

  func testAFocusFailureLeavesThePanelShownAndTheLinkBringsFocusBack() async throws {
    let surface = PanelSurfaceDouble()
    let client = FixedClient(results: [try Self.reportResult()])
    client.focusAnswer = .success(.failed(reason: .applicationNotActivated, detail: nil))
    let (controller, viewModel) = try makeController(surface: surface, client: client)
    await viewModel.summon(by: .link)
    await viewModel.confirm()
    // The focus took the window's key status but failed.
    surface.isKeyWindow = false
    XCTAssertTrue(viewModel.isShown)
    XCTAssertTrue(surface.isVisible)
    await viewModel.summon(by: .link)
    XCTAssertEqual(surface.focusRequests, 1)
    XCTAssertTrue(surface.isKeyWindow)
    XCTAssertEqual(viewModel.notice, .focusFailed(reason: .applicationNotActivated, detail: nil))
    withExtendedLifetime(controller) {}
  }
}

/// Every search times out; no focus is asked for.
final class TimedOutSearchClient: PanelDaemonClient, @unchecked Sendable {
  func search(_ query: Query) async -> Result<DaemonSearchAnswer, DaemonCallFailure> {
    .failure(.timedOut)
  }

  func focus(_ thingId: ThingId) async -> Result<FocusOutcome, DaemonCallFailure> {
    .failure(.timedOut)
  }
}

/// Searches fail with a timeout until told to succeed; the focus answer is
/// set by the test.
final class SwitchingClient: PanelDaemonClient, @unchecked Sendable {
  let results: [SearchResult]
  var searchesSucceed = false
  var focusAnswer: Result<FocusOutcome, DaemonCallFailure> = .success(.focused)

  init(results: [SearchResult]) {
    self.results = results
  }

  func search(_ query: Query) async -> Result<DaemonSearchAnswer, DaemonCallFailure> {
    searchesSucceed
      ? .success(DaemonSearchAnswer(results: results, kinds: [])) : .failure(.timedOut)
  }

  func focus(_ thingId: ThingId) async -> Result<FocusOutcome, DaemonCallFailure> {
    focusAnswer
  }
}
