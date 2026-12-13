// Independent tests (test-T9) of what the panel decides without AppKit: the
// view model's typing, navigation, confirmation, dismissal and failure
// display; provider text with control and bidirectional characters; the
// summon link's one spelling and its refusals; the trigger wiring from the
// monitor's raw events to the double tap detector; and the tray's commands
// and muted state.

import Foundation
import TfiiPanelCore
import TfiiPanelModel
import TfiiProtocol
import XCTest

@MainActor
final class IndependentViewModelTests: XCTestCase {
  private var client = PanelClientDouble()

  private func shownWith(_ results: [SearchResult], query: String = "q") async -> PanelViewModel {
    client = PanelClientDouble()
    client.answer(query, with: results)
    let viewModel = PanelViewModel(client: client, log: PanelLog { _ in })
    await viewModel.summon(by: .trigger)
    await viewModel.queryChanged(to: query)
    return viewModel
  }

  private let three = [
    SampleThings.result("one", title: "One"), SampleThings.result("two", title: "Two"),
    SampleThings.result("three", title: "Three"),
  ]

  func testNavigationStopsAtBothEndsAndJumpsToEach() async {
    let viewModel = await shownWith(three)
    XCTAssertEqual(viewModel.selectedIndex, 0)
    viewModel.moveSelection(.up)
    XCTAssertEqual(viewModel.selectedIndex, 0)
    viewModel.moveSelection(.last)
    XCTAssertEqual(viewModel.selectedIndex, 2)
    viewModel.moveSelection(.down)
    XCTAssertEqual(viewModel.selectedIndex, 2)
    viewModel.moveSelection(.first)
    XCTAssertEqual(viewModel.selectedIndex, 0)
    viewModel.select(rowAt: 7)
    XCTAssertEqual(viewModel.selectedIndex, 0, "a row past the end is not selected")
    viewModel.select(rowAt: -1)
    XCTAssertEqual(viewModel.selectedIndex, 0)
  }

  func testConfirmingWithNoResultsFocusesNothingAndKeepsThePanel() async {
    let viewModel = await shownWith([])
    XCTAssertNil(viewModel.selectedIndex)
    await viewModel.confirm()
    XCTAssertEqual(client.focusedThings, [])
    XCTAssertTrue(viewModel.isShown)
  }

  /// Suggestion: Return pressed twice while the first focus is in flight
  /// sends a second focus to the daemon.
  func testASecondConfirmationWhileAFocusIsInFlightSendsNoSecondFocus() async {
    let viewModel = await shownWith(three)
    client.holdFocus()
    let first = Task { await viewModel.confirm() }
    await eventually("the first focus is in flight") { [client] in client.isHoldingFocus }
    await viewModel.confirm()
    client.releaseFocus()
    await first.value
    XCTAssertEqual(client.focusedThings.count, 1, "focus requests sent")
  }

  func testEveryDismissalPathHidesThePanelAndClearsTheRows() async {
    for reason in [DismissReason.escape, .lostFocus, .trigger, .focused] {
      let viewModel = await shownWith(three)
      viewModel.dismiss(reason)
      XCTAssertFalse(viewModel.isShown)
      XCTAssertEqual(viewModel.rows, [])
      XCTAssertNil(viewModel.notice)
    }
    let viewModel = await shownWith(three)
    await viewModel.summon(by: .trigger)
    XCTAssertFalse(viewModel.isShown, "the trigger while shown dismisses")
  }

  func testEveryKindOfCallFailureIsShownWithTextAndAnnounced() async {
    let failures: [DaemonCallFailure] = [
      .unreachable(explanation: "no socket"), .timedOut, .connectionEnded, .unexpectedResult,
      .wrongGrant, .requestIdsExhausted, .requestUnencodable,
      .refused(reason: .unsupportedVersion, code: -32_000, message: "old"),
      .refused(reason: nil, code: -32_602, message: "bad"),
    ]
    for failure in failures {
      client = PanelClientDouble()
      client.fail("x", with: failure)
      let viewModel = PanelViewModel(client: client, log: PanelLog { _ in })
      await viewModel.summon(by: .link)
      await viewModel.queryChanged(to: "x")
      let notice = viewModel.notice
      XCTAssertNotNil(notice, "\(failure) swallowed")
      XCTAssertEqual(viewModel.announcement, notice?.text)
      XCTAssertFalse(notice?.text.isEmpty ?? true)
    }
  }

  func testAFocusFailureAfterThePanelLostFocusIsStillShown() async {
    let viewModel = await shownWith(three)
    client.focusAnswer = .success(.failed(reason: .applicationNotActivated, detail: nil))
    client.holdFocus()
    let confirming = Task { await viewModel.confirm() }
    await eventually("in flight") { [client] in client.isHoldingFocus }
    viewModel.dismiss(.lostFocus)
    client.releaseFocus()
    await confirming.value
    XCTAssertTrue(viewModel.isShown)
    XCTAssertEqual(
      viewModel.notice, .focusFailed(reason: .applicationNotActivated, detail: nil))
  }

  func testTheQueryIsKeptWhenTheLinkOrTheTrayMenuSummonsAShownPanel() async {
    for origin in [SummonOrigin.link, .trayMenu] {
      let viewModel = await shownWith(three, query: "keep me")
      viewModel.moveSelection(.down)
      await viewModel.summon(by: origin)
      XCTAssertTrue(viewModel.isShown)
      XCTAssertEqual(viewModel.query, "keep me")
      XCTAssertEqual(viewModel.rows.count, 3)
      XCTAssertEqual(viewModel.selectedIndex, 1)
    }
  }

  func testControlCharactersOfEveryKindAreRemovedFromProviderText() {
    let shown = ProviderText.displayable("a\u{1B}[2Jb\u{07}c\u{0A}d\u{0D}e\u{9B}31mf\u{85}g\u{7F}h")
    XCTAssertEqual(shown, "a[2Jbcde31mfgh")
  }

  /// Suggestion: a right to left override in a provider's text reverses
  /// what follows it on the same line, so an application name can make the
  /// panel's own words after it, such as "cannot be focused", read
  /// backwards. Bidirectional controls are kept.
  func testBidirectionalControlsInProviderTextCannotReorderWhatFollows() async {
    let overrideCharacters: [Unicode.Scalar] = [
      "\u{202E}", "\u{202D}", "\u{2066}", "\u{2067}", "\u{2068}", "\u{200F}",
    ]
    let kept = overrideCharacters.filter { scalar in
      ProviderText.displayable("Safari\(scalar)evil").unicodeScalars.contains(scalar)
    }.map { scalar in "U+" + String(scalar.value, radix: 16, uppercase: true) }
    XCTAssertEqual(kept, [], "bidirectional controls kept in provider text")
  }

  /// Suggestion: ProviderText says it removes line breaks, but the line and
  /// paragraph separators are not control characters, so they stay and
  /// break a title over two lines in a one line label.
  func testLineAndParagraphSeparatorsAreRemovedAsLineBreaksAre() {
    XCTAssertEqual(ProviderText.displayable("one\u{2028}two\u{2029}three"), "onetwothree")
  }

  func testARowsVisibleTextAndItsSpokenLabelAreBothFreeOfControls() async {
    let viewModel = await shownWith([
      SampleThings.result(
        "one", title: "Title\u{1B}]0;x\u{07}", context: "ctx\u{0A}line", application: "App\u{0D}")
    ])
    let row = viewModel.rows[0]
    for text in [row.title, row.context, row.applicationName, row.accessibilityLabel] {
      XCTAssertFalse(
        text.unicodeScalars.contains { scalar in scalar.properties.generalCategory == .control })
    }
  }
}

final class IndependentSummonLinkTests: XCTestCase {
  func testOnlyTheExactLinkSummons() {
    XCTAssertEqual(SummonLink.verdict(on: "tfii://summon"), .summon)
  }

  func testEveryOtherSpellingIsRefusedCountedAndNeverLogged() {
    let marker = "zqxj"
    let refused = [
      // Case variants.
      "TFII://summon", "tfii://SUMMON", "Tfii://Summon", "tfii://summoN",
      // A trailing slash, a path, a query, a fragment, and empty ones.
      "tfii://summon/", "tfii://summon/\(marker)", "tfii://summon?\(marker)=1", "tfii://summon?",
      "tfii://summon#\(marker)", "tfii://summon#", "tfii://summon/?#",
      // Other hosts, userinfo, ports.
      "tfii://\(marker)", "tfii://summon.\(marker)", "tfii://summon.", "tfii://",
      "tfii://\(marker)@summon", "tfii://\(marker):pw@summon", "tfii://:@summon",
      "tfii://summon:80", "tfii://summon:", "tfii://summon:0",
      // Percent encoding anywhere.
      "tfii://%73ummon", "tfii://summ%6Fn", "tfii%3A//summon", "tfii://summon%2F\(marker)",
      "tfii://summon%00",
      // No authority, other schemes, stray characters.
      "tfii:summon", "tfii:///summon", "tfii:/summon", "http://summon", "tfiii://summon",
      " tfii://summon", "tfii://summon ", "tfii://summon\n", "tfii://summon\u{0}",
      "tfii://summon\u{200B}", "tfii://ｓummon", "tfii://summon\u{301}", "",
      "\(marker)",
    ]
    let recorder = LogRecorder()
    var ledger = SummonLinkLedger(log: PanelLog { line in recorder.append(line) })
    for link in refused {
      guard case .refused = ledger.receive(link) else {
        XCTFail("summoned by a link of \(link.utf8.count) bytes: \(link.debugDescription)")
        continue
      }
    }
    XCTAssertEqual(ledger.summons, 0)
    let counted = SummonLinkRefusal.allCases.reduce(0) { total, category in
      total + ledger.refusals(of: category)
    }
    XCTAssertEqual(counted, refused.count)
    XCTAssertEqual(recorder.lines.count, refused.count)
    for line in recorder.lines {
      XCTAssertFalse(line.json.contains(marker), "a refused link's text was logged")
      XCTAssertFalse(line.json.contains("summon:"))
      XCTAssertEqual(Set(line.fields.keys), ["category", "bytes", "refusals_of_category"])
    }
  }

  func testOversizedLinksAreRefusedByCategoryAtAnySize() {
    let recorder = LogRecorder()
    var ledger = SummonLinkLedger(log: PanelLog { line in recorder.append(line) })
    let justOver = "tfii://summon?" + String(repeating: "a", count: SummonLink.maximumBytes)
    let huge = "tfii://summon#" + String(repeating: "b", count: 8 * 1_024 * 1_024)
    XCTAssertEqual(ledger.receive(justOver), .refused(.oversized))
    XCTAssertEqual(ledger.receive(huge), .refused(.oversized))
    XCTAssertEqual(ledger.refusals(of: .oversized), 2)
    XCTAssertEqual(recorder.lines.last?.fields["bytes"], String(huge.utf8.count))
  }

  func testAFoundationURLOfTheLinkReadsBackAsTheExactText() throws {
    // The delegate is handed URLs and reads their absoluteString.
    let url = try XCTUnwrap(URL(string: "tfii://summon"))
    XCTAssertEqual(SummonLink.verdict(on: url.absoluteString), .summon)
    let slashed = try XCTUnwrap(URL(string: "tfii://summon/"))
    XCTAssertEqual(SummonLink.verdict(on: slashed.absoluteString), .refused(.hasPath))
  }
}

final class IndependentTriggerWiringTests: XCTestCase {
  // The device dependent bits and the generic Command bit macOS sets.
  private let commandGeneric: UInt = 0x10_0000
  private let rightCommandBit: UInt = 0x0010
  private let leftCommandBit: UInt = 0x0008
  private let rightOptionBit: UInt = 0x0040
  private let optionGeneric: UInt = 0x8_0000
  private let noncoalesced: UInt = 0x0100

  private func decisions(_ events: [MonitoredKeyEvent], for modifier: ModifierKey = .rightCommand)
    -> [DoubleTapDecision]
  {
    var detector = DoubleTapDetector(modifier: modifier)
    return events.compactMap { event in event.keyboardEvent }.map { keyboardEvent in
      detector.observe(keyboardEvent)
    }
  }

  private func rightCommandTap(at seconds: Double, otherFlags: UInt = 0) -> [MonitoredKeyEvent] {
    [
      .flagsChanged(
        virtualKeyCode: 54,
        deviceFlags: commandGeneric | rightCommandBit | noncoalesced | otherFlags,
        timestampSeconds: seconds),
      .flagsChanged(
        virtualKeyCode: 54, deviceFlags: noncoalesced | otherFlags,
        timestampSeconds: seconds + 0.04),
    ]
  }

  func testTwoRightCommandTapsWithRealFlagsSummonOnTheSecondRelease() {
    let result = decisions(rightCommandTap(at: 10) + rightCommandTap(at: 10.15))
    XCTAssertEqual(result, [.noSummon, .noSummon, .noSummon, .summon])
  }

  func testLeftCommandTapsNeverSummonARightCommandTrigger() {
    let leftTap: (Double) -> [MonitoredKeyEvent] = { seconds in
      [
        .flagsChanged(
          virtualKeyCode: 55, deviceFlags: self.commandGeneric | self.leftCommandBit,
          timestampSeconds: seconds),
        .flagsChanged(virtualKeyCode: 55, deviceFlags: 0, timestampSeconds: seconds + 0.04),
      ]
    }
    XCTAssertFalse(decisions(leftTap(20) + leftTap(20.15)).contains(.summon))
  }

  func testTappingWhileTheOtherCommandIsHeldNeverSummons() {
    let held = commandGeneric | leftCommandBit
    let events: [MonitoredKeyEvent] =
      [.flagsChanged(virtualKeyCode: 55, deviceFlags: held, timestampSeconds: 30)]
      + rightCommandTap(at: 30.05, otherFlags: held) + rightCommandTap(at: 30.2, otherFlags: held)
    XCTAssertFalse(decisions(events).contains(.summon))
  }

  func testAKeyBetweenTheTapsSeenByEitherMonitorResets() {
    let events =
      rightCommandTap(at: 40)
      + [.keyDown(deviceFlags: 0, timestampSeconds: 40.08)] + rightCommandTap(at: 40.15)
    XCTAssertFalse(decisions(events).contains(.summon))
  }

  func testOptionWithALetterTwiceNeverSummonsADoubleOption() {
    let optionDown = optionGeneric | rightOptionBit
    let chordOnce: (Double) -> [MonitoredKeyEvent] = { seconds in
      [
        .flagsChanged(virtualKeyCode: 61, deviceFlags: optionDown, timestampSeconds: seconds),
        .keyDown(deviceFlags: optionDown, timestampSeconds: seconds + 0.02),
        .flagsChanged(virtualKeyCode: 61, deviceFlags: 0, timestampSeconds: seconds + 0.05),
      ]
    }
    XCTAssertFalse(decisions(chordOnce(50) + chordOnce(50.12), for: .rightOption).contains(.summon))
  }

  func testTapsFurtherApartThanTheIntervalNeverSummon() {
    XCTAssertFalse(decisions(rightCommandTap(at: 60) + rightCommandTap(at: 60.5)).contains(.summon))
  }
}

final class IndependentTrayTests: XCTestCase {
  private func inputs(_ linkState: DaemonLinkState, problems: [String] = []) -> TrayMenuInputs {
    TrayMenuInputs(
      linkState: linkState, trigger: .standard, panelStyle: .native,
      themeNames: ["Thyme", "System"], currentThemeName: "Thyme", startAtLogin: .off,
      standingProblems: problems)
  }

  func testTheDaemonUnreachableMutesWithTheReasonInStatusAndDescription() {
    let presentation = TrayMenu.presentation(
      for: inputs(.unreachable(explanation: "No such file or directory")))
    XCTAssertEqual(presentation.iconState, .muted)
    XCTAssertTrue(presentation.accessibleDescription.hasPrefix("The fuck is it?"))
    XCTAssertTrue(presentation.accessibleDescription.contains("No such file or directory"))
    XCTAssertTrue(
      presentation.entries.contains(.status("tfiid cannot be reached: No such file or directory")))
  }

  func testADegradedProviderMutesWithItsReasonInStatusAndDescription() throws {
    let providers = [
      SampleThings.provider("macos-windows", name: "Windows", sessions: [.healthy]),
      SampleThings.provider(
        "browser-bridge", name: "Browser",
        sessions: [.healthy, .degraded(reason: .permissionMissing, detail: nil)]),
    ]
    let presentation = TrayMenu.presentation(for: inputs(.connected(providers: providers)))
    XCTAssertEqual(presentation.iconState, .muted)
    XCTAssertTrue(presentation.accessibleDescription.contains("degraded"))
    XCTAssertTrue(presentation.accessibleDescription.contains("a permission is missing"))
  }

  func testEveryProviderHealthyIsActive() {
    let providers = [SampleThings.provider("macos-windows", name: "Windows", sessions: [.healthy])]
    XCTAssertEqual(
      TrayMenu.presentation(for: inputs(.connected(providers: providers))).iconState, .active)
  }

  @MainActor
  func testEveryMenuCommandReachesTheModelAndQuitAsksNothingOfTheDaemon() async throws {
    let client = PanelClientDouble()
    let storage = InMemorySettingsStorage()
    let loginItem = LoginItemDouble()
    var quits = 0
    let coordinator = PanelCoordinator(
      viewModel: PanelViewModel(client: client, log: PanelLog { _ in }),
      settingsStore: PanelSettingsStore(storage: storage), loginItem: loginItem,
      themes: ThemeCatalogue(
        builtIn: [
          try PanelResources.loadBuiltInTheme(.thyme).get(),
          try PanelResources.loadBuiltInTheme(.system).get(),
        ], user: []),
      quit: { quits += 1 }, log: PanelLog { _ in })
    let presentation = TrayMenu.presentation(for: coordinator.trayInputs())
    var commands: [TrayMenuCommand] = []
    func collect(_ entries: [TrayMenuEntry]) {
      for entry in entries {
        switch entry {
        case .action(_, let command, _): commands.append(command)
        case .submenu(_, let inner): collect(inner)
        default: break
        }
      }
    }
    collect(presentation.entries)
    XCTAssertEqual(commands.last, .quit)
    for command in commands where command != .quit {
      await coordinator.perform(command)
    }
    XCTAssertEqual(client.searchedQueries, [""], "Search summons the panel, which searches")
    XCTAssertTrue(coordinator.viewModel.isShown)
    XCTAssertEqual(loginItem.requests, [true])
    XCTAssertEqual(coordinator.currentTheme.theme.name, "System")
    XCTAssertEqual(coordinator.settings.panelStyle, .drawn)
    await coordinator.perform(.quit)
    XCTAssertEqual(quits, 1)
    XCTAssertEqual(client.focusedThings, [])
  }
}
