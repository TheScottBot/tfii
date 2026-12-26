import AppKit
import TfiiPanelInterface
import TfiiPanelModel
import XCTest

/// The window that asks the first launch question about Start at login
/// (DM1, T27): its buttons, keys and labels, and the answer each way out
/// gives. The window is never seen: it is made fully transparent before it
/// is ordered in, and the test runner is never activated.
@MainActor
final class LoginQuestionWindowTests: UnseenWindowsTestCase {
  private var broughtToFront: [NSWindow] = []
  private var toldOfFront: XCTestExpectation?

  override func setUp() async throws {
    try await super.setUp()
    _ = NSApplication.shared
    broughtToFront = []
  }

  private func makeQuestion() -> LoginQuestionWindow {
    UnseenWindows.loginQuestion { [unowned self] window in
      self.broughtToFront.append(window)
      window.orderFrontRegardless()
      self.toldOfFront?.fulfill()
    }
  }

  /// Asks, waits until the window is in front, does `act`, and returns
  /// the answer.
  private func answer(
    _ question: LoginQuestionWindow, by act: (LoginQuestionWindow) -> Void
  ) async throws -> LoginQuestionAnswer {
    let inFront = expectation(description: "the question is in front")
    toldOfFront = inFront
    let asking = Task { await question.ask(.standard) }
    await fulfillment(of: [inFront], timeout: interfaceBackstop)
    XCTAssertTrue(question.window.isVisible, "the question was never shown")
    act(question)
    let answer = await asking.value
    XCTAssertFalse(question.window.isVisible)
    return answer
  }

  func testTheQuestionIsShownWithItsWordsAndBroughtToTheFront() async throws {
    let question = makeQuestion()
    _ = try await answer(question) { question in
      XCTAssertEqual(self.broughtToFront, [question.window])
      XCTAssertEqual(question.titleLabel.stringValue, LoginQuestion.standard.title)
      XCTAssertEqual(question.messageLabel.stringValue, LoginQuestion.standard.message)
      XCTAssertEqual(question.startButton.title, "Start at login")
      XCTAssertEqual(question.notNowButton.title, "Not now")
      XCTAssertEqual(question.window.title, TrayMenu.productName)
      question.notNowButton.performClick(nil)
    }
  }

  func testStartAtLoginIsTheDefaultButtonOnReturnAndNotNowIsOnEscape() async throws {
    let question = makeQuestion()
    // Read before the window is shown: AppKit takes Return off a default
    // button whose window is in front without the keyboard, as it is here.
    XCTAssertEqual(question.startButton.keyEquivalent, "\r")
    _ = try await answer(question) { question in
      XCTAssertTrue(question.window.defaultButtonCell === question.startButton.cell)
      XCTAssertEqual(question.notNowButton.keyEquivalent, "\u{1b}")
      XCTAssertTrue(question.window.initialFirstResponder === question.startButton)
      question.notNowButton.performClick(nil)
    }
  }

  func testEveryPartIsLabelledForVoiceOver() async throws {
    let question = makeQuestion()
    _ = try await answer(question) { question in
      // A control is exposed to VoiceOver through its cell.
      XCTAssertEqual(question.titleLabel.cell?.accessibilityRole(), .staticText)
      XCTAssertEqual(
        question.titleLabel.cell?.accessibilityValue() as? String, LoginQuestion.standard.title)
      XCTAssertEqual(question.messageLabel.cell?.accessibilityRole(), .staticText)
      XCTAssertEqual(
        question.messageLabel.cell?.accessibilityValue() as? String,
        LoginQuestion.standard.message)
      XCTAssertEqual(question.startButton.cell?.accessibilityRole(), .button)
      XCTAssertEqual(question.startButton.accessibilityTitle(), "Start at login")
      XCTAssertEqual(question.notNowButton.cell?.accessibilityRole(), .button)
      XCTAssertEqual(question.notNowButton.accessibilityTitle(), "Not now")
      XCTAssertEqual(question.window.accessibilityTitle(), TrayMenu.productName)
      XCTAssertEqual(
        question.window.contentView?.accessibilityLabel(), LoginQuestion.standard.title)
      question.notNowButton.performClick(nil)
    }
  }

  func testStartAtLoginAnswersYes() async throws {
    let answer = try await answer(makeQuestion()) { question in
      question.startButton.performClick(nil)
    }
    XCTAssertEqual(answer, .startAtLogin)
  }

  func testNotNowAnswersNo() async throws {
    let answer = try await answer(makeQuestion()) { question in
      question.notNowButton.performClick(nil)
    }
    XCTAssertEqual(answer, .notNow)
  }

  func testClosingTheWindowIsADismissal() async throws {
    let answer = try await answer(makeQuestion()) { question in
      question.window.performClose(nil)
    }
    XCTAssertEqual(answer, .dismissed)
  }
}
