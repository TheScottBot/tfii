// The window that explains the one permission tfii needs (section 13, The
// permission window). What it says, and when it opens and closes, is decided in
// TfiiPanelModel (`PanelCoordinator`).

import AppKit
import TfiiPanelModel

@MainActor
public final class PermissionWindow: NSObject, NSWindowDelegate, PermissionExplanationPresenter {
  /// The width, in the message's own font size, so that larger text widens the
  /// window and does not only make it taller.
  static let widthInFontSizes: CGFloat = 40

  public private(set) lazy var window = QuestionWindow.make(delegate: self)
  public let titleLabel = NSTextField(labelWithString: "")
  public let messageLabel = NSTextField(wrappingLabelWithString: "")
  public let openSettingsButton = NSButton(title: "", target: nil, action: nil)
  public let notNowButton = NSButton(title: "", target: nil, action: nil)

  private let bringToFront: @MainActor (NSWindow) -> Void
  /// Set while the window is open.
  private var onAnswer: (@MainActor (PermissionExplanationAnswer) -> Void)?

  /// As `LoginQuestionWindow` is made: tests pass their own of both, so
  /// nothing is seen and the test runner is never activated.
  public init(
    prepareWindow: (NSWindow) -> Void = { _ in },
    bringToFront: @escaping @MainActor (NSWindow) -> Void = LoginQuestionWindow.bringToFront
  ) {
    self.bringToFront = bringToFront
    super.init()
    openSettingsButton.target = self
    openSettingsButton.action = #selector(openSettings(_:))
    notNowButton.target = self
    notNowButton.action = #selector(notNow(_:))
    QuestionWindow.fill(
      window, title: titleLabel, message: messageLabel, defaultButton: openSettingsButton,
      otherButton: notNowButton)
    prepareWindow(window)
  }

  public func show(
    _ explanation: PermissionExplanation,
    onAnswer: @escaping @MainActor (PermissionExplanationAnswer) -> Void
  ) {
    let wasOpen = self.onAnswer != nil
    self.onAnswer = onAnswer
    if !wasOpen {
      titleLabel.stringValue = explanation.title
      messageLabel.stringValue = explanation.message
      openSettingsButton.title = explanation.openSettingsButton
      notNowButton.title = explanation.notNowButton
      let fontSize = messageLabel.font?.pointSize ?? NSFont.smallSystemFontSize
      QuestionWindow.fit(
        window, title: titleLabel, message: messageLabel, width: fontSize * Self.widthInFontSizes)
      window.center()
      window.makeFirstResponder(openSettingsButton)
    }
    bringToFront(window)
  }

  public func close() {
    onAnswer = nil
    window.orderOut(nil)
  }

  public func windowWillClose(_ notification: Foundation.Notification) {
    answerNotNow()
  }

  @objc private func openSettings(_ sender: Any?) {
    onAnswer?(.openSettings)
  }

  @objc private func notNow(_ sender: Any?) {
    answerNotNow()
  }

  private func answerNotNow() {
    let answer = onAnswer
    close()
    answer?(.notNow)
  }
}
