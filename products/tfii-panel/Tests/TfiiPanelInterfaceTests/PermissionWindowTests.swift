import AppKit
import TfiiPanelModel
import XCTest

@testable import TfiiPanelInterface

/// The window that explains the permission: its words, buttons, keys and
/// labels, and that its text fits. The window is never seen, as in
/// `LoginQuestionWindowTests`.
@MainActor
final class PermissionWindowTests: UnseenWindowsTestCase {
  private var timesBroughtToFront = 0
  private var answers: [PermissionExplanationAnswer] = []
  private let explanation = PermissionExplanation.forMacOS(
    OperatingSystemVersion(majorVersion: 27, minorVersion: 3, patchVersion: 0))

  override func setUp() async throws {
    try await super.setUp()
    _ = NSApplication.shared
    timesBroughtToFront = 0
    answers = []
  }

  private func makeWindow() -> PermissionWindow {
    UnseenWindows.permission { [unowned self] window in
      self.timesBroughtToFront += 1
      window.orderFrontRegardless()
    }
  }

  private func show(_ shown: PermissionWindow, _ explanation: PermissionExplanation? = nil) {
    shown.show(explanation ?? self.explanation) { [unowned self] answer in
      self.answers.append(answer)
    }
  }

  func testItShowsItsWordsInFrontWithItsKeysAndLabels() {
    let shown = makeWindow()
    XCTAssertFalse(shown.window.isVisible)
    // Read before the window is shown, as for the login question.
    XCTAssertEqual(shown.openSettingsButton.keyEquivalent, "\r")
    XCTAssertEqual(shown.notNowButton.keyEquivalent, "\u{1b}")
    show(shown)
    XCTAssertTrue(shown.window.isVisible)
    XCTAssertEqual(timesBroughtToFront, 1)
    XCTAssertTrue(shown.window.defaultButtonCell === shown.openSettingsButton.cell)
    XCTAssertTrue(shown.window.initialFirstResponder === shown.openSettingsButton)
    XCTAssertEqual(shown.window.accessibilityTitle(), TrayMenu.productName)
    XCTAssertEqual(shown.window.contentView?.accessibilityLabel(), explanation.title)
    for (label, words) in [
      (shown.titleLabel, explanation.title), (shown.messageLabel, explanation.message),
    ] {
      XCTAssertEqual(label.cell?.accessibilityRole(), .staticText)
      XCTAssertEqual(label.cell?.accessibilityValue() as? String, words)
    }
    for (button, words) in [
      (shown.openSettingsButton, "Open System Settings"), (shown.notNowButton, "Not Now"),
    ] {
      XCTAssertEqual(button.cell?.accessibilityRole(), .button)
      XCTAssertEqual(button.accessibilityTitle(), words)
    }
    shown.close()
  }

  func testOpenSystemSettingsLeavesItOpenAndNotNowClosesIt() {
    let shown = makeWindow()
    show(shown)
    shown.openSettingsButton.performClick(nil)
    XCTAssertEqual(answers, [.openSettings])
    XCTAssertTrue(shown.window.isVisible)
    shown.notNowButton.performClick(nil)
    XCTAssertEqual(answers, [.openSettings, .notNow])
    XCTAssertFalse(shown.window.isVisible)
  }

  func testClosingTheWindowIsNotNowSaidOnce() {
    let shown = makeWindow()
    show(shown)
    shown.window.performClose(nil)
    XCTAssertEqual(answers, [.notNow])
    XCTAssertFalse(shown.window.isVisible)
  }

  func testClosedByThePanelItGivesNoAnswerAndCanBeShownAgain() {
    let shown = makeWindow()
    show(shown)
    shown.close()
    XCTAssertFalse(shown.window.isVisible)
    XCTAssertEqual(answers, [])
    show(shown)
    XCTAssertTrue(shown.window.isVisible)
    shown.close()
  }

  func testShownWhileOpenItComesToTheFrontWhereItWasLeft() {
    let shown = makeWindow()
    show(shown)
    let moved = shown.window.frame.offsetBy(dx: -40, dy: -30)
    shown.window.setFrame(moved, display: false)
    show(shown)
    XCTAssertEqual(timesBroughtToFront, 2)
    XCTAssertEqual(shown.window.frame, moved)
    shown.close()
  }

  func testTheWholeTextFitsAtEverySizeForBothTexts() throws {
    let earlier = PermissionExplanation.forMacOS(
      OperatingSystemVersion(majorVersion: 27, minorVersion: 2, patchVersion: 0))
    for words in [explanation, earlier] {
      for scale in [1.0, 1.5, 2.0] {
        let shown = makeWindow()
        shown.titleLabel.font = .boldSystemFont(ofSize: NSFont.systemFontSize * scale)
        shown.messageLabel.font = .systemFont(ofSize: NSFont.smallSystemFontSize * scale)
        show(shown, words)
        let content = try XCTUnwrap(shown.window.contentView)
        content.layoutSubtreeIfNeeded()
        for label in [shown.titleLabel, shown.messageLabel] {
          let needed = try XCTUnwrap(label.cell).cellSize(
            forBounds: NSRect(
              x: 0, y: 0, width: label.bounds.width, height: .greatestFiniteMagnitude))
          XCTAssertGreaterThanOrEqual(label.bounds.height + 0.5, needed.height, "\(scale)")
          XCTAssertGreaterThanOrEqual(label.bounds.width + 0.5, needed.width, "\(scale)")
        }
        for part in [
          shown.titleLabel, shown.messageLabel, shown.openSettingsButton, shown.notNowButton,
        ] {
          XCTAssertTrue(
            content.bounds.contains(part.convert(part.bounds, to: content)), "\(scale): \(part)")
        }
        // A 13 inch MacBook's screen, less its menu bar, at its usual scale.
        XCTAssertLessThan(shown.window.frame.height, 820, "\(scale)")
        XCTAssertLessThan(shown.window.frame.width, 1440, "\(scale)")
        shown.close()
      }
    }
  }

  func testLargerTextWidensTheWindowInProportion() {
    let widths = [1.0, 2.0].map { scale in
      let shown = makeWindow()
      shown.messageLabel.font = .systemFont(ofSize: NSFont.smallSystemFontSize * scale)
      show(shown)
      defer { shown.close() }
      return shown.window.contentView?.bounds.width ?? 0
    }
    XCTAssertGreaterThan(widths[0], 0)
    XCTAssertEqual(widths[1], 2 * widths[0], accuracy: 1)
  }
}
