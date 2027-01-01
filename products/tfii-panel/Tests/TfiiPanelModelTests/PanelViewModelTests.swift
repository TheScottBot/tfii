import Foundation
import TfiiPanelModel
import TfiiProtocol
import XCTest

/// A panel client double: answers searches from a table keyed by query text,
/// and focus from a scripted outcome, recording every call. A search can be
/// held until the test releases it, to deliver answers out of order.
final class PanelClientDouble: PanelDaemonClient, @unchecked Sendable {
  private let lock = NSLock()
  private var searchAnswers: [String: Result<DaemonSearchAnswer, DaemonCallFailure>] = [:]
  private var heldQueries: Set<String> = []
  private var heldSearches: [String: CheckedContinuation<Void, Never>] = [:]
  private var searched: [String] = []
  private var focused: [ThingId] = []
  var focusAnswer: Result<FocusOutcome, DaemonCallFailure> = .success(.focused)

  var searchedQueries: [String] { lock.withLock { searched } }
  var focusedThings: [ThingId] { lock.withLock { focused } }

  func answer(_ queryText: String, with results: [SearchResult]) {
    lock.withLock {
      searchAnswers[queryText] = .success(
        DaemonSearchAnswer(results: results, kinds: DaemonReplies.kinds))
    }
  }

  func fail(_ queryText: String, with failure: DaemonCallFailure) {
    lock.withLock { searchAnswers[queryText] = .failure(failure) }
  }

  func hold(_ queryText: String) {
    _ = lock.withLock { heldQueries.insert(queryText) }
  }

  func release(_ queryText: String) {
    let held = lock.withLock { heldSearches.removeValue(forKey: queryText) }
    held?.resume()
  }

  func isHolding(_ queryText: String) -> Bool {
    lock.withLock { heldSearches[queryText] != nil }
  }

  func search(_ query: Query) async -> Result<DaemonSearchAnswer, DaemonCallFailure> {
    let queryText = query.value
    let mustHold = lock.withLock {
      searched.append(queryText)
      return heldQueries.remove(queryText) != nil
    }
    if mustHold {
      await withCheckedContinuation { (continuation: CheckedContinuation<Void, Never>) in
        lock.withLock { heldSearches[queryText] = continuation }
        Happenings.tell()
      }
    }
    return lock.withLock {
      searchAnswers[queryText]
        ?? .success(DaemonSearchAnswer(results: [], kinds: DaemonReplies.kinds))
    }
  }

  private var focusHeld = false
  private var heldFocus: CheckedContinuation<Void, Never>?

  var isHoldingFocus: Bool { lock.withLock { heldFocus != nil } }

  func holdFocus() {
    lock.withLock { focusHeld = true }
  }

  /// Hands the held focus over, so another can be held beside it.
  func takeHeldFocus() -> CheckedContinuation<Void, Never>? {
    lock.withLock {
      let waiting = heldFocus
      heldFocus = nil
      return waiting
    }
  }

  func releaseFocus() {
    takeHeldFocus()?.resume()
  }

  func focus(_ thingId: ThingId) async -> Result<FocusOutcome, DaemonCallFailure> {
    let mustHold = lock.withLock {
      focused.append(thingId)
      let hold = focusHeld
      focusHeld = false
      return hold
    }
    if mustHold {
      await withCheckedContinuation { (continuation: CheckedContinuation<Void, Never>) in
        lock.withLock { heldFocus = continuation }
        Happenings.tell()
      }
    }
    return lock.withLock { focusAnswer }
  }
}

@MainActor
final class PanelViewModelTests: XCTestCase {
  private var client = PanelClientDouble()
  private var logLines: [PanelLogLine] = []

  private func makeViewModel() -> PanelViewModel {
    client = PanelClientDouble()
    return PanelViewModel(client: client, log: PanelLog { _ in })
  }

  private let three = [
    SampleThings.result("one", title: "README.md", context: "Terminal · Window · tfii"),
    SampleThings.result(
      "two", title: "Inbox", context: "Safari · tab 2 of 3 · ← Drafts · → Sent", kind: "tab",
      application: "Safari", position: 1),
    SampleThings.result("three", title: "zsh", context: "Terminal · Window"),
  ]

  // MARK: Summoning

  func testSummoningShowsAnEmptyQueryAndSearchesAtOnce() async {
    let viewModel = makeViewModel()
    client.answer("", with: three)
    await viewModel.summon(by: .trigger)
    XCTAssertTrue(viewModel.isShown)
    XCTAssertEqual(viewModel.query, "")
    XCTAssertEqual(client.searchedQueries, [""])
    XCTAssertEqual(viewModel.rows.map(\.title), ["README.md", "Inbox", "zsh"])
    XCTAssertEqual(viewModel.selectedIndex, 0)
  }

  func testTheTriggerWhileShownDismisses() async {
    let viewModel = makeViewModel()
    await viewModel.summon(by: .trigger)
    await viewModel.summon(by: .trigger)
    XCTAssertFalse(viewModel.isShown)
  }

  func testTheLinkWhileShownKeepsItShownWithTheQuery() async {
    let viewModel = makeViewModel()
    await viewModel.summon(by: .trigger)
    await viewModel.queryChanged(to: "rea")
    await viewModel.summon(by: .link)
    XCTAssertTrue(viewModel.isShown)
    XCTAssertEqual(viewModel.query, "rea")
  }

  func testASecondSummonAfterDismissalStartsAfresh() async {
    let viewModel = makeViewModel()
    await viewModel.summon(by: .link)
    await viewModel.queryChanged(to: "rea")
    viewModel.dismiss(.escape)
    await viewModel.summon(by: .link)
    XCTAssertEqual(viewModel.query, "")
  }

  // MARK: Typing

  func testEveryChangeOfTheQuerySearchesWithTheRawText() async {
    let viewModel = makeViewModel()
    client.answer("ap:Safari in", with: [three[1]])
    await viewModel.summon(by: .trigger)
    await viewModel.queryChanged(to: "ap:Safari in")
    XCTAssertEqual(client.searchedQueries, ["", "ap:Safari in"])
    XCTAssertEqual(viewModel.rows.map(\.title), ["Inbox"])
  }

  func testAnAnswerToAnOlderQueryNeverReplacesTheNewerOnesResults() async {
    let viewModel = makeViewModel()
    await viewModel.summon(by: .trigger)
    client.answer("r", with: three)
    client.answer("re", with: [three[0]])
    client.hold("r")
    let heldClient = client
    async let older: Void = viewModel.queryChanged(to: "r")
    await until("the older search is held") { heldClient.isHolding("r") }
    await viewModel.queryChanged(to: "re")
    client.release("r")
    await older
    XCTAssertEqual(viewModel.rows.map(\.title), ["README.md"])
  }

  func testAQueryOverTheProtocolsBoundIsShownAndNotSent() async {
    let viewModel = makeViewModel()
    await viewModel.summon(by: .trigger)
    let tooLong = String(repeating: "q", count: Query.maximumLength + 1)
    await viewModel.queryChanged(to: tooLong)
    XCTAssertEqual(client.searchedQueries, [""])
    XCTAssertEqual(viewModel.notice, .queryTooLong(maximumCharacters: Query.maximumLength))
  }

  func testAnEditRefusedAsTooLongKeepsTheQueryAndItsResultsAndSaysWhy() async {
    let viewModel = makeViewModel()
    client.answer("", with: three)
    await viewModel.summon(by: .trigger)
    let rowsBefore = viewModel.rows
    viewModel.queryEditRefusedAsTooLong()
    XCTAssertEqual(viewModel.notice, .queryTooLong(maximumCharacters: Query.maximumLength))
    XCTAssertEqual(viewModel.query, "")
    XCTAssertEqual(viewModel.rows, rowsBefore)
    XCTAssertEqual(client.searchedQueries, [""], "nothing more is sent")
  }

  func testARefusedQueryShowsTheDaemonsMessageAndClearsTheRows() async {
    let viewModel = makeViewModel()
    client.answer("", with: three)
    client.fail(
      "kind:", with: .refused(reason: .invalidQuery, code: -32_000, message: "kind needs a value"))
    await viewModel.summon(by: .trigger)
    await viewModel.queryChanged(to: "kind:")
    XCTAssertEqual(viewModel.notice, .queryRefused(message: "kind needs a value"))
    XCTAssertEqual(viewModel.rows, [])
    XCTAssertNil(viewModel.selectedIndex)
  }

  func testAnUnreachableDaemonIsShownWithItsReason() async {
    let viewModel = makeViewModel()
    client.fail("", with: .unreachable(explanation: "no such file"))
    await viewModel.summon(by: .trigger)
    XCTAssertEqual(viewModel.notice, .daemonUnreachable(explanation: "no such file"))
    XCTAssertTrue(viewModel.isShown)
  }

  func testASuccessfulSearchClearsAnEarlierFailure() async {
    let viewModel = makeViewModel()
    client.fail("", with: .timedOut)
    await viewModel.summon(by: .trigger)
    XCTAssertEqual(
      viewModel.notice, .daemonCallFailed(explanation: "the daemon did not answer in time"))
    client.answer("z", with: [three[2]])
    await viewModel.queryChanged(to: "z")
    XCTAssertNil(viewModel.notice)
  }

  /// The same answer makes no row again, but only while its rows are shown.
  func testTheSameAnswerAfterAFailureIsShownAgain() async {
    let viewModel = makeViewModel()
    client.answer("", with: three)
    await viewModel.summon(by: .trigger)
    let shownRows = viewModel.rows
    XCTAssertEqual(shownRows.count, 3)
    client.fail("z", with: .timedOut)
    await viewModel.queryChanged(to: "z")
    XCTAssertEqual(viewModel.rows, [])
    await viewModel.queryChanged(to: "")
    XCTAssertEqual(viewModel.rows, shownRows)
    XCTAssertEqual(viewModel.selectedIndex, 0)
  }

  // MARK: Navigation

  func testArrowsMoveTheSelectionAndStopAtEachEnd() async {
    let viewModel = makeViewModel()
    client.answer("", with: three)
    await viewModel.summon(by: .trigger)
    viewModel.moveSelection(.up)
    XCTAssertEqual(viewModel.selectedIndex, 0)
    viewModel.moveSelection(.down)
    viewModel.moveSelection(.down)
    viewModel.moveSelection(.down)
    XCTAssertEqual(viewModel.selectedIndex, 2)
    viewModel.moveSelection(.first)
    XCTAssertEqual(viewModel.selectedIndex, 0)
    viewModel.moveSelection(.last)
    XCTAssertEqual(viewModel.selectedIndex, 2)
  }

  func testNoResultsMeansNoSelectionAndNavigationDoesNothing() async {
    let viewModel = makeViewModel()
    await viewModel.summon(by: .trigger)
    viewModel.moveSelection(.down)
    XCTAssertNil(viewModel.selectedIndex)
  }

  func testNewResultsSelectTheFirstRow() async {
    let viewModel = makeViewModel()
    client.answer("", with: three)
    client.answer("z", with: [three[2], three[0]])
    await viewModel.summon(by: .trigger)
    viewModel.moveSelection(.last)
    await viewModel.queryChanged(to: "z")
    XCTAssertEqual(viewModel.selectedIndex, 0)
  }

  func testChoosingARowWithThePointerSelectsIt() async {
    let viewModel = makeViewModel()
    client.answer("", with: three)
    await viewModel.summon(by: .trigger)
    viewModel.select(rowAt: 2)
    XCTAssertEqual(viewModel.selectedIndex, 2)
    viewModel.select(rowAt: 7)
    XCTAssertEqual(viewModel.selectedIndex, 2)
  }

  // MARK: Confirmation

  func testConfirmingFocusesTheSelectedThingAndDismisses() async throws {
    let viewModel = makeViewModel()
    client.answer("", with: three)
    await viewModel.summon(by: .trigger)
    viewModel.moveSelection(.down)
    await viewModel.confirm()
    XCTAssertEqual(client.focusedThings, [try ThingId("two")])
    XCTAssertFalse(viewModel.isShown)
  }

  func testAFailedFocusIsShownWithTheProvidersReasonAndThePanelStays() async throws {
    let viewModel = makeViewModel()
    client.answer("", with: three)
    client.focusAnswer = .success(
      .failed(reason: .applicationNotActivated, detail: try Detail("Safari did not come forward")))
    await viewModel.summon(by: .trigger)
    await viewModel.confirm()
    XCTAssertTrue(viewModel.isShown)
    XCTAssertEqual(
      viewModel.notice,
      .focusFailed(reason: .applicationNotActivated, detail: "Safari did not come forward"))
    XCTAssertEqual(
      viewModel.notice?.text,
      "Could not focus it: the application did not come forward. Safari did not come forward")
    XCTAssertEqual(viewModel.announcement, viewModel.notice?.text)
  }

  func testAThingNoLongerOpenIsShownAsGone() async {
    let viewModel = makeViewModel()
    client.answer("", with: three)
    client.focusAnswer = .success(.notFound)
    await viewModel.summon(by: .trigger)
    await viewModel.confirm()
    XCTAssertTrue(viewModel.isShown)
    XCTAssertEqual(viewModel.notice, .thingGone)
  }

  func testAFocusCallThatFailsIsShownNotSwallowed() async {
    let viewModel = makeViewModel()
    client.answer("", with: three)
    client.focusAnswer = .failure(.connectionEnded)
    await viewModel.summon(by: .trigger)
    await viewModel.confirm()
    XCTAssertTrue(viewModel.isShown)
    XCTAssertEqual(
      viewModel.notice, .daemonCallFailed(explanation: "the connection to the daemon ended"))
  }

  func testLosingFocusWhileAFocusIsInFlightNeitherDismissesNorHidesAFailure() async throws {
    let viewModel = makeViewModel()
    client.answer("", with: three)
    client.focusAnswer = .success(.failed(reason: .timedOut, detail: nil))
    await viewModel.summon(by: .trigger)
    let focusing = client
    focusing.holdFocus()
    async let confirming: Void = viewModel.confirm()
    await until("the focus is in flight") { focusing.isHoldingFocus }
    // Focusing another application takes key focus from the panel.
    viewModel.dismiss(.lostFocus)
    XCTAssertTrue(viewModel.isShown)
    focusing.releaseFocus()
    await confirming
    XCTAssertTrue(viewModel.isShown)
    XCTAssertEqual(viewModel.notice, .focusFailed(reason: .timedOut, detail: nil))
    XCTAssertEqual(
      viewModel.notice?.text, "Could not focus it: the provider did not answer in time.")
  }

  func testConfirmingWithNothingSelectedDoesNothing() async {
    let viewModel = makeViewModel()
    await viewModel.summon(by: .trigger)
    await viewModel.confirm()
    XCTAssertEqual(client.focusedThings, [])
    XCTAssertTrue(viewModel.isShown)
  }

  func testProviderTextWithControlCharactersIsShownWithoutThem() async throws {
    let viewModel = makeViewModel()
    client.answer("", with: three)
    client.focusAnswer = .success(
      .failed(reason: .other, detail: try Detail("bad\u{1B}[2Jtitle\u{0007}")))
    await viewModel.summon(by: .trigger)
    await viewModel.confirm()
    XCTAssertEqual(viewModel.notice, .focusFailed(reason: .other, detail: "bad[2Jtitle"))
  }

  // MARK: A focus and the query or summon it belongs to

  func testReturnWaitsForTheResultsOfTheQueryAsTyped() async throws {
    let viewModel = makeViewModel()
    client.answer("", with: three)
    client.answer("zsh", with: [three[2]])
    await viewModel.summon(by: .trigger)
    let heldClient = client
    heldClient.hold("zsh")
    async let typing: Void = viewModel.queryChanged(to: "zsh")
    await until("the search is held") { heldClient.isHolding("zsh") }
    await viewModel.confirm()
    XCTAssertEqual(client.focusedThings, [])
    heldClient.release("zsh")
    await typing
    XCTAssertEqual(client.focusedThings, [try ThingId("three")])
    XCTAssertFalse(viewModel.isShown)
  }

  func testTypingOnWithdrawsAReturnThatWaited() async {
    let viewModel = makeViewModel()
    await viewModel.summon(by: .trigger)
    client.answer("zsh", with: [three[2]])
    let heldClient = client
    heldClient.hold("zs")
    async let typing: Void = viewModel.queryChanged(to: "zs")
    await until("the search is held") { heldClient.isHolding("zs") }
    await viewModel.confirm()
    await viewModel.queryChanged(to: "zsh")
    heldClient.release("zs")
    await typing
    XCTAssertEqual(client.focusedThings, [])
    XCTAssertTrue(viewModel.isShown)
  }

  func testARowThePersonChoseIsFocusedWithoutWaiting() async throws {
    let viewModel = makeViewModel()
    client.answer("", with: three)
    await viewModel.summon(by: .trigger)
    let heldClient = client
    heldClient.hold("z")
    async let typing: Void = viewModel.queryChanged(to: "z")
    await until("the search is held") { heldClient.isHolding("z") }
    viewModel.select(rowAt: 1)
    await viewModel.confirm()
    XCTAssertEqual(client.focusedThings, [try ThingId("two")])
    heldClient.release("z")
    await typing
  }

  func testWhatIsTypedDuringAFailedFocusIsSearchedAndKeepsTheFailure() async {
    let viewModel = makeViewModel()
    client.answer("", with: three)
    client.answer("zsh", with: [three[2]])
    client.focusAnswer = .success(.notFound)
    await viewModel.summon(by: .trigger)
    let heldClient = client
    heldClient.holdFocus()
    async let confirming: Void = viewModel.confirm()
    await until("the focus is in flight") { heldClient.isHoldingFocus }
    heldClient.hold("zsh")
    async let typing: Void = viewModel.queryChanged(to: "zsh")
    await until("the search is held") { heldClient.isHolding("zsh") }
    heldClient.releaseFocus()
    await confirming
    heldClient.release("zsh")
    await typing
    XCTAssertEqual(viewModel.rows.map(\.title), ["zsh"])
    XCTAssertEqual(viewModel.notice, .thingGone)
    await viewModel.queryChanged(to: "")
    XCTAssertNil(viewModel.notice)
  }

  /// Starts a focus that is held, dismisses the panel, then runs `meanwhile`
  /// before the focus is answered.
  private func answerAFocusAfterEscape(
    _ viewModel: PanelViewModel, meanwhile: () async -> Void
  ) async {
    client.answer("", with: three)
    await viewModel.summon(by: .trigger)
    let heldClient = client
    heldClient.holdFocus()
    async let confirming: Void = viewModel.confirm()
    await until("the focus is in flight") { heldClient.isHoldingFocus }
    viewModel.dismiss(.escape)
    await meanwhile()
    heldClient.releaseFocus()
    await confirming
  }

  func testAnEarlierSummonsFocusNeverDismissesANewOne() async throws {
    let viewModel = makeViewModel()
    await answerAFocusAfterEscape(viewModel) {
      await viewModel.summon(by: .trigger)
      await viewModel.queryChanged(to: "new")
    }
    XCTAssertTrue(viewModel.isShown)
    XCTAssertEqual(viewModel.query, "new")
  }

  func testANewSummonFocusesAndLosesFocusWhateverAnEarlierOneWaitsFor() async throws {
    let viewModel = makeViewModel()
    await answerAFocusAfterEscape(viewModel) {
      await viewModel.summon(by: .trigger)
      viewModel.dismiss(.lostFocus)
      XCTAssertFalse(viewModel.isShown)
      await viewModel.summon(by: .trigger)
      viewModel.moveSelection(.down)
      await viewModel.confirm()
      XCTAssertEqual(client.focusedThings, [try? ThingId("one"), try? ThingId("two")])
    }
    XCTAssertFalse(viewModel.isShown)
  }

  func testAFailureAfterEscapeShowsThePanelAgainWithItsResults() async {
    let viewModel = makeViewModel()
    client.focusAnswer = .success(.notFound)
    await answerAFocusAfterEscape(viewModel) {}
    XCTAssertTrue(viewModel.isShown)
    XCTAssertEqual(viewModel.notice, .thingGone)
    XCTAssertEqual(viewModel.rows.count, 3)
  }

  func testAnEarlierSummonsFailureIsShownInANewOneWithItsRows() async {
    let viewModel = makeViewModel()
    client.focusAnswer = .success(.notFound)
    client.answer("zsh", with: [three[2]])
    await answerAFocusAfterEscape(viewModel) {
      await viewModel.summon(by: .trigger)
      await viewModel.queryChanged(to: "zsh")
    }
    XCTAssertEqual(viewModel.notice, .thingGone)
    XCTAssertEqual(viewModel.rows.map(\.title), ["zsh"])
  }

  func testAFailureIsNotShownOnceALaterSummonWasDismissedToo() async {
    let viewModel = makeViewModel()
    client.focusAnswer = .success(.notFound)
    await answerAFocusAfterEscape(viewModel) {
      await viewModel.summon(by: .trigger)
      viewModel.dismiss(.escape)
    }
    XCTAssertFalse(viewModel.isShown)
  }

  // MARK: Dismissal

  func testEscapeAndLosingFocusDismissWithoutActing() async {
    let viewModel = makeViewModel()
    client.answer("", with: three)
    await viewModel.summon(by: .trigger)
    viewModel.dismiss(.escape)
    XCTAssertFalse(viewModel.isShown)
    await viewModel.summon(by: .trigger)
    viewModel.dismiss(.lostFocus)
    XCTAssertFalse(viewModel.isShown)
    XCTAssertEqual(client.focusedThings, [])
  }

  func testAnAnswerArrivingAfterDismissalIsNotApplied() async {
    let viewModel = makeViewModel()
    await viewModel.summon(by: .trigger)
    client.answer("late", with: three)
    client.hold("late")
    let heldClient = client
    async let pending: Void = viewModel.queryChanged(to: "late")
    await until("the search is held") { heldClient.isHolding("late") }
    viewModel.dismiss(.escape)
    client.release("late")
    await pending
    XCTAssertEqual(viewModel.rows, [])
  }

  // MARK: Changes while shown

  func testAChangeWhileShownSearchesAgainAndAChangeWhileHiddenDoesNot() async {
    let viewModel = makeViewModel()
    await viewModel.summon(by: .trigger)
    await viewModel.queryChanged(to: "a")
    await viewModel.thingsChanged()
    XCTAssertEqual(client.searchedQueries, ["", "a", "a"])
    viewModel.dismiss(.escape)
    await viewModel.thingsChanged()
    XCTAssertEqual(client.searchedQueries, ["", "a", "a"])
  }

  func testARefreshKeepsTheSelectedThingSelectedWhenItIsStillThere() async {
    let viewModel = makeViewModel()
    client.answer("", with: three)
    await viewModel.summon(by: .trigger)
    viewModel.moveSelection(.last)
    client.answer("", with: [three[2], three[0], three[1]])
    await viewModel.thingsChanged()
    XCTAssertEqual(viewModel.selectedIndex, 0)
    XCTAssertEqual(viewModel.rows.first?.title, "zsh")
  }

  // MARK: What assistive technology reads

  func testTheResultCountIsAnnouncedAsItChanges() async {
    let viewModel = makeViewModel()
    client.answer("", with: three)
    client.answer("i", with: [three[1]])
    await viewModel.summon(by: .trigger)
    XCTAssertEqual(viewModel.announcement, "3 results")
    await viewModel.queryChanged(to: "i")
    XCTAssertEqual(viewModel.announcement, "1 result")
    await viewModel.queryChanged(to: "nothing")
    XCTAssertEqual(viewModel.announcement, "No results")
  }

  func testEachRowIsToldApartByTextNotColour() async {
    let viewModel = makeViewModel()
    client.answer("", with: three)
    await viewModel.summon(by: .trigger)
    let inbox = viewModel.rows[1]
    // The kind's display name from the welcome, or the kind itself without one.
    XCTAssertEqual(viewModel.rows[0].kindLabel, "Window")
    XCTAssertEqual(inbox.kindLabel, "tab")
    XCTAssertEqual(inbox.applicationName, "Safari")
    // The daemon's line names the application and the kind; the row shows
    // it as given but for the unseen marks before its arrows, its neighbours
    // on a line of their own, and reads its separators as pauses and its
    // arrows as words, without the marks.
    XCTAssertEqual(inbox.detail, "Safari · tab 2 of 3")
    XCTAssertEqual(inbox.neighbourLine, "\u{200E}← Drafts · \u{200E}→ Sent")
    XCTAssertEqual(
      inbox.accessibilityLabel, "Inbox, Safari, tab 2 of 3, left: Drafts, right: Sent")
  }

  /// The one row shown for a result.
  private func row(for result: SearchResult) async throws -> PanelResultRow {
    let viewModel = makeViewModel()
    client.answer("", with: [result])
    await viewModel.summon(by: .trigger)
    return try XCTUnwrap(viewModel.rows.first)
  }

  func testATabsNeighboursHaveALineOfTheirOwn() async throws {
    let place = "Firefox · Browser tab 24 of 52"
    for (neighbours, shown, spoken) in [
      (
        " · ← Icons: The Front Buttons · → Your Repositories",
        "\u{200E}← Icons: The Front Buttons · \u{200E}→ Your Repositories",
        ", left: Icons: The Front Buttons, right: Your Repositories"
      ),
      (" · ← Drafts", "\u{200E}← Drafts", ", left: Drafts"),
      (" · → Sent", "\u{200E}→ Sent", ", right: Sent"),
    ] {
      let row = try await row(
        for: SampleThings.result(
          "x", title: "TheScottBot/the-front-buttons", context: place + neighbours, position: 23))
      XCTAssertEqual(row.detail, place)
      XCTAssertEqual(row.neighbourLine, shown)
      XCTAssertEqual(
        row.accessibilityLabel,
        "TheScottBot/the-front-buttons, Firefox, Browser tab 24 of 52" + spoken)
    }
    let alone = try await row(
      for: SampleThings.result("x", title: "Only", context: "Firefox · Browser tab", position: 0))
    XCTAssertEqual(alone.detail, "Firefox · Browser tab")
    XCTAssertNil(alone.neighbourLine)
  }

  func testTheReasonATabCannotBeFocusedStaysOnTheDetailLine() async throws {
    let row = try await row(
      for: SampleThings.result(
        "x", title: "Inbox", context: "Firefox · Browser tab 2 of 3 · ← Drafts · → Sent",
        focusable: .notFocusable(reason: .permissionMissing), position: 1))
    XCTAssertEqual(
      row.detail, "Firefox · Browser tab 2 of 3 · cannot be focused: a permission is missing")
    XCTAssertEqual(row.neighbourLine, "\u{200E}← Drafts · \u{200E}→ Sent")
    XCTAssertEqual(
      row.accessibilityLabel,
      "Inbox, Firefox, Browser tab 2 of 3, left: Drafts, right: Sent, "
        + "cannot be focused: a permission is missing")
  }

  /// A parent's title may hold an arrow of its own. Its Thing has no place
  /// among its siblings, so its line names no neighbours and is not split.
  func testAnArrowInAParentsTitleSplitsNoLine() async throws {
    let context = "GoLand · Plan · ← Back · → Next · Editor tab"
    let row = try await row(for: SampleThings.result("x", title: "main.go", context: context))
    XCTAssertEqual(row.detail, context)
    XCTAssertNil(row.neighbourLine)
    XCTAssertEqual(
      row.accessibilityLabel, "main.go, GoLand, Plan, ← Back, → Next, Editor tab")
  }

  func testATitleBeginningWithACombiningMarkHidesNoArrow() async throws {
    let row = try await row(
      for: SampleThings.result(
        "x", title: "Inbox", context: "Safari · tab 2 of 3 · ← \u{301}x · → \u{301}y · z",
        position: 1))
    XCTAssertEqual(row.detail, "Safari · tab 2 of 3")
    XCTAssertEqual(
      Array(try XCTUnwrap(row.neighbourLine).unicodeScalars),
      Array("\u{200E}← \u{301}x · \u{200E}→ \u{301}y · z".unicodeScalars),
      "only the arrows are marked, not every separator")
    XCTAssertEqual(
      Array(row.accessibilityLabel.unicodeScalars),
      Array("Inbox, Safari, tab 2 of 3, left: \u{301}x, right: \u{301}y, z".unicodeScalars))
  }

  func testAnEmptyContextLineStillNamesTheApplicationAndKind() async {
    let viewModel = makeViewModel()
    client.answer("", with: [SampleThings.result("x", title: "Bare", context: "")])
    await viewModel.summon(by: .trigger)
    XCTAssertEqual(viewModel.rows[0].detail, "Terminal · Window")
    XCTAssertEqual(viewModel.rows[0].accessibilityLabel, "Bare, Terminal, Window")
  }

  func testAThingThatCannotBeFocusedSaysSoInText() async {
    let viewModel = makeViewModel()
    let blocked = SearchResult(
      thing: SampleThings.thing(
        "x", title: "Secret", focusable: .notFocusable(reason: .permissionMissing)),
      context: try! ContextLine("Terminal · Window"))
    client.answer("", with: [blocked])
    await viewModel.summon(by: .trigger)
    XCTAssertEqual(
      viewModel.rows[0].unavailableReason, "cannot be focused: a permission is missing")
    XCTAssertEqual(
      viewModel.rows[0].detail, "Terminal · Window · cannot be focused: a permission is missing")
    XCTAssertEqual(
      viewModel.rows[0].accessibilityLabel,
      "Secret, Terminal, Window, cannot be focused: a permission is missing")
  }

  func testEveryChangeIsReportedToTheView() async {
    let viewModel = makeViewModel()
    var reports = 0
    viewModel.onChange = { _ in reports += 1 }
    await viewModel.summon(by: .trigger)
    XCTAssertGreaterThanOrEqual(reports, 1)
    let before = reports
    viewModel.dismiss(.escape)
    XCTAssertEqual(reports, before + 1)
  }

  // MARK: Standing notices

  func testStandingNoticesAreShownWithEverySummonUntilCleared() async {
    let viewModel = makeViewModel()
    viewModel.setStandingNotices(["Accessibility is not granted"])
    await viewModel.summon(by: .link)
    XCTAssertEqual(viewModel.standingNotices, ["Accessibility is not granted"])
    viewModel.dismiss(.escape)
    await viewModel.summon(by: .link)
    XCTAssertEqual(viewModel.standingNotices, ["Accessibility is not granted"])
    viewModel.setStandingNotices([])
    XCTAssertEqual(viewModel.standingNotices, [])
  }

  // MARK: Review round 1

  func testEverySummonThatLeavesThePanelShownAsksForFocus() async {
    let viewModel = makeViewModel()
    await viewModel.summon(by: .trigger)
    XCTAssertEqual(viewModel.focusRequests, 1)
    await viewModel.summon(by: .link)
    await viewModel.summon(by: .trayMenu)
    XCTAssertEqual(viewModel.focusRequests, 3)
    XCTAssertTrue(viewModel.isShown)
    await viewModel.summon(by: .trigger)
    XCTAssertFalse(viewModel.isShown)
    XCTAssertEqual(viewModel.focusRequests, 3)
  }

  func testAPanelThatDidNotTakeFocusSaysSoAndLogsIt() async {
    client = PanelClientDouble()
    let logged = LogRecorder()
    let viewModel = PanelViewModel(client: client, log: PanelLog { line in logged.append(line) })
    await viewModel.summon(by: .link)
    viewModel.panelDidNotTakeFocus()
    XCTAssertEqual(viewModel.notice, .panelNotFocused)
    XCTAssertEqual(viewModel.announcement, PanelNotice.panelNotFocused.text)
    XCTAssertTrue(logged.lines.contains { line in line.event == "panel_focus_not_taken" })
  }

  func testASecondReturnDuringAFocusSendsNothing() async {
    let viewModel = makeViewModel()
    client.answer("", with: three)
    await viewModel.summon(by: .link)
    client.holdFocus()
    let first = Task { await viewModel.confirm() }
    await until("focus in flight") { [client] in client.isHoldingFocus }
    await viewModel.confirm()
    client.releaseFocus()
    await first.value
    XCTAssertEqual(client.focusedThings.count, 1)
  }

  // MARK: Review round 2

  func testAFailureWhileUnfocusedIsShownOnceFocusIsTaken() async {
    let viewModel = makeViewModel()
    client.answer("", with: three)
    client.fail("x", with: .timedOut)
    await viewModel.summon(by: .link)
    viewModel.panelDidNotTakeFocus()
    await viewModel.queryChanged(to: "x")
    XCTAssertEqual(viewModel.notice, .panelNotFocused, "focus keeps priority")
    let failureNotice = PanelNotice.daemonCallFailed(
      explanation: DaemonCallFailure.timedOut.explanation)
    XCTAssertEqual(viewModel.announcement, failureNotice.text, "the failure is still announced")
    viewModel.panelTookFocus()
    XCTAssertEqual(viewModel.notice, failureNotice)
  }

  func testASuccessWhileUnfocusedDropsTheFailureBehindTheFocusNotice() async {
    let viewModel = makeViewModel()
    client.answer("", with: three)
    client.fail("x", with: .timedOut)
    client.answer("xy", with: three)
    await viewModel.summon(by: .link)
    viewModel.panelDidNotTakeFocus()
    await viewModel.queryChanged(to: "x")
    await viewModel.queryChanged(to: "xy")
    viewModel.panelTookFocus()
    XCTAssertNil(viewModel.notice)
  }
}
