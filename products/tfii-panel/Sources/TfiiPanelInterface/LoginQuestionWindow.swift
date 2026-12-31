// The first launch question about Start at login (DM1, T27), as a window of
// its own: what is asked, and when, is decided in TfiiPanelModel
// (`PanelCoordinator.askAboutStartAtLoginIfNeverAsked`). The window is not
// modal, so the trigger, the link and the tray work while it is open, and
// it brings the app to the front, since an agent app is not active at
// launch and its window would otherwise open behind the frontmost app's.

import AppKit
import TfiiPanelModel

@MainActor
public final class LoginQuestionWindow: NSObject, NSWindowDelegate, LoginQuestionPresenter {
  public private(set) lazy var window = QuestionWindow.make(delegate: self)
  public let titleLabel = NSTextField(labelWithString: "")
  public let messageLabel = NSTextField(wrappingLabelWithString: "")
  public let startButton = NSButton(title: "", target: nil, action: nil)
  public let notNowButton = NSButton(title: "", target: nil, action: nil)

  private let bringToFront: @MainActor (NSWindow) -> Void
  private var pending: CheckedContinuation<LoginQuestionAnswer, Never>?

  /// `prepareWindow` is given the window before it is ever shown, and
  /// `bringToFront` shows it; tests pass their own, so nothing is seen and
  /// the test runner is never activated.
  public init(
    prepareWindow: (NSWindow) -> Void = { _ in },
    bringToFront: @escaping @MainActor (NSWindow) -> Void = LoginQuestionWindow.bringToFront
  ) {
    self.bringToFront = bringToFront
    super.init()
    buildViews()
    prepareWindow(window)
  }

  /// Activates the app and brings the window in front of every other.
  public static func bringToFront(_ window: NSWindow) {
    QuestionWindow.bringToFront(window)
  }

  public func ask(_ question: LoginQuestion) async -> LoginQuestionAnswer {
    // One question at a time: one still open is closed as dismissed.
    finish(.dismissed)
    titleLabel.stringValue = question.title
    messageLabel.stringValue = question.message
    startButton.title = question.startButton
    notNowButton.title = question.notNowButton
    QuestionWindow.fit(window, title: titleLabel, message: messageLabel, width: 380)
    window.center()
    return await withCheckedContinuation { continuation in
      pending = continuation
      window.makeFirstResponder(startButton)
      bringToFront(window)
    }
  }

  public func windowWillClose(_ notification: Foundation.Notification) {
    finish(.dismissed)
  }

  @objc private func startAtLogin(_ sender: Any?) {
    finish(.startAtLogin)
  }

  @objc private func notNow(_ sender: Any?) {
    finish(.notNow)
  }

  private func finish(_ answer: LoginQuestionAnswer) {
    guard let pending else { return }
    self.pending = nil
    window.orderOut(nil)
    pending.resume(returning: answer)
  }

  private func buildViews() {
    startButton.target = self
    startButton.action = #selector(startAtLogin(_:))
    notNowButton.target = self
    notNowButton.action = #selector(notNow(_:))
    QuestionWindow.fill(
      window, title: titleLabel, message: messageLabel, defaultButton: startButton,
      otherButton: notNowButton)
  }
}
