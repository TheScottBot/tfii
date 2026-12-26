import Foundation
import TfiiPanelCore
import TfiiPanelModel
import XCTest

/// A question presenter double: answers at once with the answer given, and
/// records each question and what the settings held while it was open.
@MainActor
final class LoginQuestionDouble: LoginQuestionPresenter {
  var answer = LoginQuestionAnswer.notNow
  var asked: [LoginQuestion] = []
  /// Called while the question is open, before it is answered.
  var whileOpen: () -> Void = {}

  func ask(_ question: LoginQuestion) async -> LoginQuestionAnswer {
    asked.append(question)
    whileOpen()
    return answer
  }
}

/// A presenter that holds its question open until the test answers it.
@MainActor
final class HeldLoginQuestion: LoginQuestionPresenter {
  /// Counts the question once it can be answered.
  let opened = Counter()
  var asked = 0
  private var pending: CheckedContinuation<LoginQuestionAnswer, Never>?

  func ask(_ question: LoginQuestion) async -> LoginQuestionAnswer {
    asked += 1
    guard pending == nil else {
      // A second question while one is open is a fault; answering it at
      // once keeps the first one answerable, so the test fails, not hangs.
      XCTFail("asked a second time while the question was open")
      return .dismissed
    }
    return await withCheckedContinuation { continuation in
      pending = continuation
      _ = opened.increment()
    }
  }

  func answer(_ answer: LoginQuestionAnswer) {
    pending?.resume(returning: answer)
    pending = nil
  }
}

/// The first launch question about Start at login (DM1, T27): asked once,
/// never when the login item is already on, and a yes goes through the
/// menu's own Start at login.
@MainActor
final class LoginQuestionTests: XCTestCase {
  private var storage = InMemorySettingsStorage()
  private var loginItem = LoginItemDouble()
  private var question = LoginQuestionDouble()

  override func setUp() async throws {
    try await super.setUp()
    storage = InMemorySettingsStorage()
    loginItem = LoginItemDouble()
    question = LoginQuestionDouble()
  }

  /// A coordinator over the test's settings and login item, as each launch
  /// of the app makes one.
  private func launch() throws -> PanelCoordinator {
    try thymeOnlyCoordinator(storage: storage, loginItem: loginItem)
  }

  /// Waits for the held question to open, failing rather than waiting for
  /// ever when it is never asked.
  private func waitUntilOpen(_ held: HeldLoginQuestion) async throws {
    let opened = held.opened
    await until("the question is asked") { opened.value == 1 }
    if opened.value == 0 { throw CancellationError() }
  }

  func testTheQuestionIsWordedInThePanelsVoice() {
    XCTAssertEqual(LoginQuestion.standard.title, "Start tfii at login?")
    XCTAssertEqual(LoginQuestion.standard.startButton, "Start at login")
    XCTAssertEqual(LoginQuestion.standard.notNowButton, "Not now")
    XCTAssertFalse(LoginQuestion.standard.message.isEmpty)
  }

  func testTheFirstLaunchAsksOnceAndRemembersThatItAsked() async throws {
    let coordinator = try launch()
    await coordinator.askAboutStartAtLoginIfNeverAsked(using: question)
    XCTAssertEqual(question.asked, [.standard])
    XCTAssertTrue(coordinator.settings.loginQuestionAsked)
    XCTAssertEqual(storage.values["login_question_asked"] as? Bool, true)
    await coordinator.askAboutStartAtLoginIfNeverAsked(using: question)
    XCTAssertEqual(question.asked.count, 1)
  }

  func testALaterLaunchOverTheSameSettingsDoesNotAskAgain() async throws {
    try await launch().askAboutStartAtLoginIfNeverAsked(using: question)
    let later = LoginQuestionDouble()
    try await launch().askAboutStartAtLoginIfNeverAsked(using: later)
    XCTAssertEqual(question.asked.count, 1)
    XCTAssertEqual(later.asked, [])
  }

  func testNeverAskedWhenStartAtLoginIsAlreadyOnAndRememberedWithoutAsking() async throws {
    loginItem.current = .on
    let coordinator = try launch()
    await coordinator.askAboutStartAtLoginIfNeverAsked(using: question)
    XCTAssertEqual(question.asked, [])
    XCTAssertEqual(loginItem.requests, [])
    XCTAssertEqual(storage.values["login_question_asked"] as? Bool, true)
    // Turned off later from the menu, it is still never asked.
    loginItem.current = .off
    try await launch().askAboutStartAtLoginIfNeverAsked(using: question)
    XCTAssertEqual(question.asked, [])
  }

  func testNotAskedWhileStartAtLoginAwaitsApprovalAndAskedOnceItIsOff() async throws {
    loginItem.current = .unknown(explanation: "waiting for approval in System Settings")
    try await launch().askAboutStartAtLoginIfNeverAsked(using: question)
    XCTAssertEqual(question.asked, [])
    XCTAssertEqual(loginItem.requests, [])
    XCTAssertNil(storage.values["login_question_asked"])
    loginItem.current = .off
    try await launch().askAboutStartAtLoginIfNeverAsked(using: question)
    XCTAssertEqual(question.asked, [.standard])
    XCTAssertEqual(storage.values["login_question_asked"] as? Bool, true)
  }

  func testNotAskedOutsideAnInstalledAppAndTheFlagLeftAsItWas() async throws {
    loginItem.current = .unknown(explanation: "only an installed app can start at login")
    storage.values["login_question_asked"] = false
    let coordinator = try launch()
    await coordinator.askAboutStartAtLoginIfNeverAsked(using: question)
    XCTAssertEqual(question.asked, [])
    XCTAssertFalse(coordinator.settings.loginQuestionAsked)
    XCTAssertEqual(storage.values["login_question_asked"] as? Bool, false)
    loginItem.current = .off
    try await launch().askAboutStartAtLoginIfNeverAsked(using: question)
    XCTAssertEqual(question.asked.count, 1)
  }

  func testAYesRegistersThroughStartAtLoginAndTheMenuIsTicked() async throws {
    question.answer = .startAtLogin
    let coordinator = try launch()
    var trayChanges = 0
    coordinator.onTrayChange = { trayChanges += 1 }
    await coordinator.askAboutStartAtLoginIfNeverAsked(using: question)
    XCTAssertEqual(loginItem.requests, [true])
    XCTAssertEqual(coordinator.trayInputs().startAtLogin, .on)
    XCTAssertEqual(coordinator.trayInputs().standingProblems, [])
    XCTAssertGreaterThan(trayChanges, 0)
  }

  func testNotNowRegistersNothing() async throws {
    question.answer = .notNow
    let coordinator = try launch()
    await coordinator.askAboutStartAtLoginIfNeverAsked(using: question)
    XCTAssertEqual(loginItem.requests, [])
    XCTAssertEqual(coordinator.trayInputs().startAtLogin, .off)
    XCTAssertEqual(storage.values["login_question_asked"] as? Bool, true)
  }

  func testADismissedQuestionCountsAsAnswered() async throws {
    question.answer = .dismissed
    try await launch().askAboutStartAtLoginIfNeverAsked(using: question)
    XCTAssertEqual(loginItem.requests, [])
    XCTAssertEqual(storage.values["login_question_asked"] as? Bool, true)
    try await launch().askAboutStartAtLoginIfNeverAsked(using: question)
    XCTAssertEqual(question.asked.count, 1)
  }

  func testAFailedRegistrationIsReportedAsTheMenuReportsIt() async throws {
    question.answer = .startAtLogin
    loginItem.refusal = "the operation could not be completed"
    let coordinator = try launch()
    await coordinator.askAboutStartAtLoginIfNeverAsked(using: question)
    let reported = "Start at login could not be changed: the operation could not be completed"
    XCTAssertEqual(coordinator.trayInputs().standingProblems, [reported])
    XCTAssertTrue(coordinator.viewModel.standingNotices.contains(reported))
    XCTAssertEqual(coordinator.trayInputs().startAtLogin, .off)
    // Asked and answered, so not asked again even though it failed.
    XCTAssertEqual(storage.values["login_question_asked"] as? Bool, true)
  }

  func testNothingIsRememberedWhileTheQuestionIsOpen() async throws {
    var heldWhileOpen: [Any?] = []
    question.whileOpen = { [unowned self] in
      heldWhileOpen.append(self.storage.values["login_question_asked"])
    }
    try await launch().askAboutStartAtLoginIfNeverAsked(using: question)
    XCTAssertEqual(heldWhileOpen.count, 1)
    XCTAssertNil(heldWhileOpen.first ?? nil)
  }

  func testAQuitBeforeAnAnswerAsksAgainAtTheNextLaunch() async throws {
    let held = HeldLoginQuestion()
    let first = try launch()
    let asking = Task { await first.askAboutStartAtLoginIfNeverAsked(using: held) }
    try await waitUntilOpen(held)
    // The app quits here: the next launch reads the same settings.
    try await launch().askAboutStartAtLoginIfNeverAsked(using: question)
    XCTAssertEqual(question.asked.count, 1)
    held.answer(.notNow)
    await asking.value
  }

  func testAQuestionAlreadyOpenIsNotAskedTwice() async throws {
    let held = HeldLoginQuestion()
    let coordinator = try launch()
    let asking = Task { await coordinator.askAboutStartAtLoginIfNeverAsked(using: held) }
    try await waitUntilOpen(held)
    await coordinator.askAboutStartAtLoginIfNeverAsked(using: held)
    XCTAssertEqual(held.asked, 1)
    held.answer(.notNow)
    await asking.value
    XCTAssertEqual(storage.values["login_question_asked"] as? Bool, true)
  }

  func testTheTrayAndTheSearchWorkWhileTheQuestionIsOpen() async throws {
    let held = HeldLoginQuestion()
    let coordinator = try launch()
    let asking = Task { await coordinator.askAboutStartAtLoginIfNeverAsked(using: held) }
    try await waitUntilOpen(held)
    await coordinator.viewModel.summon(by: .trigger)
    XCTAssertTrue(coordinator.viewModel.isShown)
    await coordinator.perform(.search)
    XCTAssertTrue(coordinator.viewModel.isShown)
    held.answer(.dismissed)
    await asking.value
  }
}
