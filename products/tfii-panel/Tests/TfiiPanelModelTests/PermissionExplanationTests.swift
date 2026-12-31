import Foundation
import TfiiPanelModel
import TfiiProtocol
import XCTest

/// A window double: records what it is told to show, and answers when the test
/// does.
@MainActor
final class PermissionPresenterDouble: PermissionExplanationPresenter {
  var shown: [PermissionExplanation] = []
  var closings = 0
  private var onAnswer: ((PermissionExplanationAnswer) -> Void)?

  var isOpen: Bool { onAnswer != nil }

  func show(
    _ explanation: PermissionExplanation,
    onAnswer: @escaping @MainActor (PermissionExplanationAnswer) -> Void
  ) {
    shown.append(explanation)
    self.onAnswer = onAnswer
  }

  func close() {
    closings += 1
    onAnswer = nil
  }

  func answer(_ answer: PermissionExplanationAnswer) {
    let onAnswer = onAnswer
    if answer == .notNow { self.onAnswer = nil }
    onAnswer?(answer)
  }
}

/// The window that explains the permission (section 13): when it opens and
/// closes, what it says for each macOS, and the one address it opens.
@MainActor
final class PermissionExplanationTests: XCTestCase {
  private var storage = InMemorySettingsStorage()
  private var loginItem = LoginItemDouble()
  private var window = PermissionPresenterDouble()
  private var opened: [String] = []
  private var canOpen = true

  override func setUp() async throws {
    try await super.setUp()
    storage = InMemorySettingsStorage()
    storage.values["login_question_asked"] = true
    loginItem = LoginItemDouble()
    window = PermissionPresenterDouble()
    opened = []
    canOpen = true
  }

  private static func version(_ major: Int, _ minor: Int, _ patch: Int = 0)
    -> OperatingSystemVersion
  {
    OperatingSystemVersion(majorVersion: major, minorVersion: minor, patchVersion: patch)
  }

  private func windows(_ sessions: ProviderStatus...) -> DaemonLinkState {
    .connected(providers: [
      SampleThings.provider("macos-windows", name: "Windows", sessions: sessions)
    ])
  }

  private let missing = ProviderStatus.degraded(reason: .permissionMissing, detail: nil)

  private func makeCoordinator(on version: OperatingSystemVersion = version(27, 3)) throws
    -> PanelCoordinator
  {
    try thymeOnlyCoordinator(
      storage: storage, loginItem: loginItem, systemVersion: version,
      openSettingsPage: { [unowned self] address in
        self.opened.append(address)
        return self.canOpen
      })
  }

  /// A launch at which the login question was answered long ago.
  private func launch(on version: OperatingSystemVersion = version(27, 3)) async throws
    -> PanelCoordinator
  {
    let coordinator = try makeCoordinator(on: version)
    await coordinator.askAtLaunch(
      loginQuestion: LoginQuestionDouble(), permissionExplanation: window)
    return coordinator
  }

  private func menuOffersIt(_ coordinator: PanelCoordinator) -> Bool {
    TrayMenu.presentation(for: coordinator.trayInputs()).entries.contains(
      .action(title: TrayMenu.explainPermissionTitle, command: .explainPermission, checked: false))
  }

  // MARK: What it says

  func testFromMacOS273ItSaysHowWhatTheWarningsAreAndWhatTfiiDoes() {
    let explanation = PermissionExplanation.forMacOS(Self.version(27, 3))
    XCTAssertEqual(explanation.title, "Let tfii see your windows")
    XCTAssertEqual(explanation.openSettingsButton, "Open System Settings")
    XCTAssertEqual(explanation.notNowButton, "Not Now")
    var rest = explanation.message[...]
    for words in [
      "one permission, to see your windows and bring them to the front",
      "System & App Protection Override", "plus button", "tfii-provider-macos-windows",
      "Recently Requested", "several red warnings, the same for any app",
      "not what tfii does", "The permission is wide", "read the titles of windows",
      "sends nothing off your Mac", "Choose Apps", "by its name", "until tomorrow",
      "At Any Time",
    ] {
      guard let found = rest.range(of: words) else {
        XCTFail("not said, or not in this order: \(words)")
        return
      }
      rest = rest[found.upperBound...]
    }
  }

  func testBeforeMacOS273ItIsShorterAndNamesAccessibility() {
    let earlier = PermissionExplanation.forMacOS(Self.version(27, 2, 9)).message
    let later = PermissionExplanation.forMacOS(Self.version(27, 3)).message
    XCTAssertLessThan(earlier.count, later.count)
    for words in [
      "Accessibility", "tfii-provider-macos-windows", "The permission is wide",
      "sends nothing off your Mac",
    ] {
      XCTAssertTrue(earlier.contains(words), words)
    }
    for words in ["warning", "Choose Apps", "Recently Requested", "Override"] {
      XCTAssertFalse(earlier.contains(words), words)
    }
    XCTAssertFalse(later.contains("Accessibility"))
  }

  func testTheWindowIsGivenTheWordsOfTheMacOSItRunsOn() async throws {
    for version in [Self.version(27, 2), Self.version(27, 3), Self.version(28, 0)] {
      storage.values["permission_explained"] = nil
      try await launch(on: version).setLinkState(windows(missing))
      XCTAssertEqual(window.shown.last, .forMacOS(version))
    }
    XCTAssertEqual(window.shown.count, 3)
  }

  // MARK: When it opens by itself

  func testItOpensByItselfOnceAndNeverAgain() async throws {
    let first = try await launch()
    XCTAssertEqual(window.shown, [])
    first.setLinkState(windows(missing))
    XCTAssertEqual(window.shown.count, 1)
    // Remembered as it opens, so a quit while it is open does not repeat it.
    XCTAssertEqual(storage.values["permission_explained"] as? Bool, true)
    window.answer(.notNow)
    first.setLinkState(windows(missing))
    first.setLinkState(windows(.healthy))
    first.setLinkState(windows(missing))
    XCTAssertEqual(window.shown.count, 1)

    try await launch().setLinkState(windows(missing))
    XCTAssertEqual(window.shown.count, 1)
  }

  func testItOpensWhenOnlySomeApplicationsAreRefused() async throws {
    let some = ProviderStatus.degraded(
      reason: .permissionMissing,
      detail: try Detail("macOS does not let it see the windows of 3 applications"))
    try await launch().setLinkState(windows(some))
    XCTAssertEqual(window.shown.count, 1)
  }

  func testItDoesNotOpenWithoutAMissingPermission() async throws {
    let coordinator = try await launch()
    let browser = SampleThings.provider("browser", name: "Browser", sessions: [missing])
    for state in [
      DaemonLinkState.connecting, .unreachable(explanation: "no such file"),
      .connected(providers: nil), .connected(providers: []), .connected(providers: [browser]),
      windows(), windows(.healthy), windows(.degraded(reason: .internalError, detail: nil)),
    ] {
      coordinator.setLinkState(state)
      XCTAssertFalse(menuOffersIt(coordinator), "\(state)")
    }
    XCTAssertEqual(window.shown, [])
    // Nothing is spent: it still opens the first time the permission is missing.
    XCTAssertNotEqual(storage.values["permission_explained"] as? Bool, true)
    coordinator.setLinkState(windows(missing))
    XCTAssertEqual(window.shown.count, 1)
  }

  // MARK: Beside the login question

  /// Launches with the login question open, and gives what ends the launch.
  private func launchWithLoginQuestionOpen() async throws -> (
    PanelCoordinator, HeldLoginQuestion, Task<Void, Never>
  ) {
    storage.values["login_question_asked"] = nil
    let held = HeldLoginQuestion()
    let coordinator = try makeCoordinator()
    let window = window
    let launching = Task {
      await coordinator.askAtLaunch(loginQuestion: held, permissionExplanation: window)
    }
    let opened = held.opened
    await until("the login question is asked") { opened.value == 1 }
    return (coordinator, held, launching)
  }

  func testItWaitsForTheLoginQuestionToBeAnswered() async throws {
    let (coordinator, held, launching) = try await launchWithLoginQuestionOpen()
    coordinator.setLinkState(windows(missing))
    await coordinator.perform(.explainPermission)
    XCTAssertEqual(window.shown, [])
    XCTAssertNotEqual(storage.values["permission_explained"] as? Bool, true)
    held.answer(.notNow)
    await launching.value
    XCTAssertEqual(window.shown.count, 1)
  }

  func testChosenFromTheMenuDuringTheLoginQuestionItFollowsIt() async throws {
    storage.values["permission_explained"] = true
    let (coordinator, held, launching) = try await launchWithLoginQuestionOpen()
    coordinator.setLinkState(windows(missing))
    await coordinator.perform(.explainPermission)
    XCTAssertEqual(window.shown, [])
    held.answer(.notNow)
    await launching.value
    XCTAssertEqual(window.shown.count, 1)
  }

  func testGrantedWhileTheLoginQuestionIsOpenItDoesNotOpen() async throws {
    let (coordinator, held, launching) = try await launchWithLoginQuestionOpen()
    coordinator.setLinkState(windows(missing))
    coordinator.setLinkState(windows(.healthy))
    held.answer(.notNow)
    await launching.value
    XCTAssertEqual(window.shown, [])
  }

  // MARK: The menu

  func testTheMenuEntryOpensItAsOftenAsAskedAndGoesWithTheFault() async throws {
    storage.values["permission_explained"] = true
    let coordinator = try await launch()
    coordinator.setLinkState(windows(missing))
    XCTAssertEqual(window.shown, [])
    XCTAssertTrue(menuOffersIt(coordinator))
    for times in 1...2 {
      await coordinator.perform(.explainPermission)
      XCTAssertEqual(window.shown.count, times)
      window.answer(.notNow)
    }
    coordinator.setLinkState(windows(.healthy))
    XCTAssertFalse(menuOffersIt(coordinator))
    // Chosen from a menu drawn just before.
    await coordinator.perform(.explainPermission)
    coordinator.setLinkState(windows(missing))
    XCTAssertEqual(window.shown.count, 2)
    XCTAssertTrue(menuOffersIt(coordinator))
  }

  // MARK: Its buttons and its end

  func testOnlyTheButtonOpensThePageAndOnlyThatPage() async throws {
    let coordinator = try await launch()
    coordinator.setLinkState(windows(missing))
    await coordinator.perform(.explainPermission)
    XCTAssertEqual(opened, [])
    window.answer(.openSettings)
    let page = "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility"
    XCTAssertEqual(opened, [page])
    // Its steps are read beside System Settings, so it stays.
    XCTAssertTrue(window.isOpen)
    window.answer(.openSettings)
    XCTAssertEqual(opened, [page, page])
    window.answer(.notNow)
    coordinator.setLinkState(windows(.healthy))
    XCTAssertEqual(opened.count, 2)
  }

  func testAPageThatDoesNotOpenIsSaidUntilItDoesOrThePermissionIsGiven() async throws {
    let coordinator = try await launch()
    coordinator.setLinkState(windows(missing))
    let problem = "System Settings could not be opened. Open it yourself, at Privacy and Security"
    canOpen = false
    window.answer(.openSettings)
    XCTAssertEqual(coordinator.trayInputs().standingProblems, [problem])
    XCTAssertTrue(coordinator.viewModel.standingNotices.contains(problem))
    canOpen = true
    window.answer(.openSettings)
    XCTAssertEqual(coordinator.trayInputs().standingProblems, [])
    canOpen = false
    window.answer(.openSettings)
    coordinator.setLinkState(windows(.healthy))
    XCTAssertEqual(coordinator.trayInputs().standingProblems, [])
    XCTAssertFalse(coordinator.viewModel.standingNotices.contains(problem))
  }

  func testItClosesOnceThePermissionIsGivenAndNotBefore() async throws {
    let coordinator = try await launch()
    coordinator.setLinkState(windows(missing))
    window.answer(.openSettings)
    // The provider starting again, or the daemon, says nothing of the grant.
    for state in [
      windows(missing), windows(), .unreachable(explanation: "no such file"), .connecting,
      windows(.healthy, missing),
    ] {
      coordinator.setLinkState(state)
      XCTAssertTrue(window.isOpen, "\(state)")
    }
    coordinator.setLinkState(windows(.healthy))
    XCTAssertFalse(window.isOpen)
    XCTAssertEqual(window.closings, 1)
    // One closed already is not closed again.
    coordinator.setLinkState(windows(.healthy))
    XCTAssertEqual(window.closings, 1)
  }
}
