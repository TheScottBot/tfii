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
  public let window: NSWindow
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
    window = NSWindow(
      contentRect: NSRect(x: 0, y: 0, width: 380, height: 140),
      styleMask: [.titled, .closable], backing: .buffered, defer: true)
    self.bringToFront = bringToFront
    super.init()
    window.title = TrayMenu.productName
    window.isReleasedWhenClosed = false
    window.collectionBehavior = [.moveToActiveSpace]
    window.delegate = self
    buildViews()
    prepareWindow(window)
  }

  /// Activates the app and brings the window in front of every other.
  public static func bringToFront(_ window: NSWindow) {
    NSApp.activate()
    window.makeKeyAndOrderFront(nil)
    // Activation may be declined while another app is in use; the window
    // still comes to the front, and takes keys once clicked.
    window.orderFrontRegardless()
  }

  public func ask(_ question: LoginQuestion) async -> LoginQuestionAnswer {
    // One question at a time: one still open is closed as dismissed.
    finish(.dismissed)
    titleLabel.stringValue = question.title
    messageLabel.stringValue = question.message
    startButton.title = question.startButton
    notNowButton.title = question.notNowButton
    window.contentView?.setAccessibilityLabel(question.title)
    window.contentView?.layoutSubtreeIfNeeded()
    window.setContentSize(window.contentView?.fittingSize ?? window.frame.size)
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
    titleLabel.font = .boldSystemFont(ofSize: NSFont.systemFontSize)
    messageLabel.font = .systemFont(ofSize: NSFont.smallSystemFontSize)
    messageLabel.preferredMaxLayoutWidth = 340

    startButton.target = self
    startButton.action = #selector(startAtLogin(_:))
    // Return: the default button, drawn as such.
    startButton.keyEquivalent = "\r"
    startButton.bezelStyle = .push
    notNowButton.target = self
    notNowButton.action = #selector(notNow(_:))
    notNowButton.keyEquivalent = "\u{1b}"
    notNowButton.bezelStyle = .push

    let buttons = NSStackView(views: [notNowButton, startButton])
    buttons.orientation = .horizontal
    buttons.spacing = 12
    let spacer = NSView()
    spacer.setContentHuggingPriority(.defaultLow, for: .horizontal)
    let buttonRow = NSStackView(views: [spacer, buttons])
    buttonRow.orientation = .horizontal

    let stack = NSStackView(views: [titleLabel, messageLabel, buttonRow])
    stack.orientation = .vertical
    stack.alignment = .leading
    stack.spacing = 10
    stack.edgeInsets = NSEdgeInsets(top: 20, left: 20, bottom: 20, right: 20)
    stack.translatesAutoresizingMaskIntoConstraints = false
    buttonRow.translatesAutoresizingMaskIntoConstraints = false

    let content = NSView()
    content.addSubview(stack)
    NSLayoutConstraint.activate([
      stack.leadingAnchor.constraint(equalTo: content.leadingAnchor),
      stack.trailingAnchor.constraint(equalTo: content.trailingAnchor),
      stack.topAnchor.constraint(equalTo: content.topAnchor),
      stack.bottomAnchor.constraint(equalTo: content.bottomAnchor),
      buttonRow.widthAnchor.constraint(equalTo: stack.widthAnchor, constant: -40),
      content.widthAnchor.constraint(equalToConstant: 380),
    ])
    // VoiceOver reads the window as the question it asks.
    content.setAccessibilityElement(true)
    content.setAccessibilityRole(.group)
    window.contentView = content
    window.defaultButtonCell = startButton.cell as? NSButtonCell
    window.initialFirstResponder = startButton
  }
}
