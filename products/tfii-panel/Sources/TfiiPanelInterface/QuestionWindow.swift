// What the panel's small windows share: a title, a message and two buttons, in
// front of other windows. They are not modal, so the trigger, the link and the
// tray work while one is open.

import AppKit
import TfiiPanelModel

@MainActor
enum QuestionWindow {
  static let margin: CGFloat = 20

  static func make(delegate: any NSWindowDelegate) -> NSWindow {
    let window = NSWindow(
      contentRect: NSRect(x: 0, y: 0, width: 380, height: 140),
      styleMask: [.titled, .closable], backing: .buffered, defer: true)
    window.title = TrayMenu.productName
    window.isReleasedWhenClosed = false
    window.collectionBehavior = [.moveToActiveSpace]
    window.delegate = delegate
    return window
  }

  /// Activates the app and brings the window in front of every other.
  static func bringToFront(_ window: NSWindow) {
    NSApp.activate()
    window.makeKeyAndOrderFront(nil)
    // Activation may be declined while another app is in use; the window
    // still comes to the front, and takes keys once clicked.
    window.orderFrontRegardless()
  }

  /// Puts the parts in the window: Return is the default button, drawn as
  /// such, and Escape the other.
  static func fill(
    _ window: NSWindow, title: NSTextField, message: NSTextField, defaultButton: NSButton,
    otherButton: NSButton
  ) {
    title.font = .boldSystemFont(ofSize: NSFont.systemFontSize)
    message.font = .systemFont(ofSize: NSFont.smallSystemFontSize)
    defaultButton.keyEquivalent = "\r"
    defaultButton.bezelStyle = .push
    otherButton.keyEquivalent = "\u{1b}"
    otherButton.bezelStyle = .push

    let buttons = NSStackView(views: [otherButton, defaultButton])
    buttons.orientation = .horizontal
    buttons.spacing = 12
    let spacer = NSView()
    spacer.setContentHuggingPriority(.defaultLow, for: .horizontal)
    let buttonRow = NSStackView(views: [spacer, buttons])
    buttonRow.orientation = .horizontal

    let stack = NSStackView(views: [title, message, buttonRow])
    stack.orientation = .vertical
    stack.alignment = .leading
    stack.spacing = 10
    stack.edgeInsets = NSEdgeInsets(top: margin, left: margin, bottom: margin, right: margin)
    stack.translatesAutoresizingMaskIntoConstraints = false
    buttonRow.translatesAutoresizingMaskIntoConstraints = false

    let content = NSView()
    content.addSubview(stack)
    NSLayoutConstraint.activate([
      stack.leadingAnchor.constraint(equalTo: content.leadingAnchor),
      stack.trailingAnchor.constraint(equalTo: content.trailingAnchor),
      stack.topAnchor.constraint(equalTo: content.topAnchor),
      stack.bottomAnchor.constraint(equalTo: content.bottomAnchor),
      buttonRow.widthAnchor.constraint(equalTo: stack.widthAnchor, constant: -2 * margin),
    ])
    // VoiceOver reads the window as what it says.
    content.setAccessibilityElement(true)
    content.setAccessibilityRole(.group)
    window.contentView = content
    window.defaultButtonCell = defaultButton.cell as? NSButtonCell
    window.initialFirstResponder = defaultButton
  }

  /// Makes the window `width` wide and as tall as its words then need.
  static func fit(_ window: NSWindow, title: NSTextField, message: NSTextField, width: CGFloat) {
    message.preferredMaxLayoutWidth = width - 2 * margin
    guard let content = window.contentView else { return }
    content.setAccessibilityLabel(title.stringValue)
    content.layoutSubtreeIfNeeded()
    window.setContentSize(NSSize(width: width, height: content.fittingSize.height))
  }
}
