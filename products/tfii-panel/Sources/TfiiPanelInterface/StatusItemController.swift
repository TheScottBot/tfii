// The tray icon in the menu bar (section 13, Tray icon): an NSStatusItem
// whose image the Rust renderer draws and whose menu is TrayMenu's data.
// A status item's menu is reached by VoiceOver and by the menu bar's own
// keyboard navigation, as Thyme's is, so it needs nothing more for keyboard
// access than a label and a menu.

import AppKit
import TfiiPanelCore
import TfiiPanelModel

/// Receives the menu's choices and hands each command on.
@MainActor
public final class TrayMenuTarget: NSObject {
  private let perform: (TrayMenuCommand) -> Void

  public init(perform: @escaping (TrayMenuCommand) -> Void) {
    self.perform = perform
  }

  /// A menu item's command, carried as its represented object.
  final class CommandBox: NSObject {
    let command: TrayMenuCommand
    init(_ command: TrayMenuCommand) {
      self.command = command
    }
  }

  @objc func menuItemChosen(_ sender: NSMenuItem) {
    guard let box = sender.representedObject as? CommandBox else { return }
    perform(box.command)
  }
}

public enum TrayMenuBuilder {
  @MainActor
  public static func menu(for presentation: TrayPresentation, target: TrayMenuTarget) -> NSMenu {
    menu(entries: presentation.entries, target: target)
  }

  @MainActor
  private static func menu(entries: [TrayMenuEntry], target: TrayMenuTarget) -> NSMenu {
    let menu = NSMenu()
    // Items are enabled or not as the entries say, not by AppKit's
    // validation of the target.
    menu.autoenablesItems = false
    for entry in entries {
      menu.addItem(menuItem(for: entry, target: target))
    }
    return menu
  }

  @MainActor
  private static func menuItem(for entry: TrayMenuEntry, target: TrayMenuTarget) -> NSMenuItem {
    switch entry {
    case .status(let text):
      let menuItem = NSMenuItem(title: text, action: nil, keyEquivalent: "")
      menuItem.isEnabled = false
      return menuItem
    case .separator:
      return .separator()
    case .action(let title, let command, let checked):
      let keyEquivalent = command == .quit ? "q" : ""
      let menuItem = NSMenuItem(
        title: title, action: #selector(TrayMenuTarget.menuItemChosen(_:)),
        keyEquivalent: keyEquivalent)
      menuItem.target = target
      menuItem.representedObject = TrayMenuTarget.CommandBox(command)
      menuItem.state = checked ? .on : .off
      return menuItem
    case .submenu(let title, let entries):
      let menuItem = NSMenuItem(title: title, action: nil, keyEquivalent: "")
      menuItem.submenu = menu(entries: entries, target: target)
      return menuItem
    }
  }
}

@MainActor
public final class StatusItemController {
  /// The menu bar's own icon size, as Thyme's tray uses.
  static let iconPoints = 18

  private let statusItem: NSStatusItem
  private let target: TrayMenuTarget
  private var lastPresentation: TrayPresentation?
  private var lastStyle: TrayIconStyle?
  private var scaleObserver: NSObjectProtocol?
  public private(set) var drawnState: TrayIconState?
  /// Set when the icon could not be drawn, for the panel to show.
  public private(set) var drawingProblem: String?

  public init(target: TrayMenuTarget) {
    self.target = target
    statusItem = NSStatusBar.system.statusItem(withLength: NSStatusItem.squareLength)
    // Redrawn when the display scale changes, such as moving to another
    // screen (section 13), at the new scale.
    scaleObserver = NotificationCenter.default.addObserver(
      forName: NSWindow.didChangeBackingPropertiesNotification, object: nil, queue: .main
    ) { [weak self] _ in
      MainActor.assumeIsolated {
        self?.redraw()
      }
    }
  }

  public var button: NSStatusBarButton? { statusItem.button }
  public var isVisible: Bool { statusItem.isVisible }

  public func update(presentation: TrayPresentation, style: TrayIconStyle, visible: Bool) {
    statusItem.isVisible = visible
    let menuChanged = presentation != lastPresentation
    lastPresentation = presentation
    lastStyle = style
    if menuChanged {
      statusItem.menu = TrayMenuBuilder.menu(for: presentation, target: target)
    }
    redraw()
  }

  public func remove() {
    if let scaleObserver {
      NotificationCenter.default.removeObserver(scaleObserver)
    }
    scaleObserver = nil
    NSStatusBar.system.removeStatusItem(statusItem)
  }

  private func redraw() {
    guard let presentation = lastPresentation, let style = lastStyle,
      let button = statusItem.button
    else { return }
    let scale = Double(button.window?.backingScaleFactor ?? NSScreen.main?.backingScaleFactor ?? 2)
    do {
      button.image = try TrayIconRenderer.menuBarImage(
        points: Self.iconPoints, scale: scale, style: style, state: presentation.iconState)
      drawnState = presentation.iconState
      drawingProblem = nil
    } catch {
      // The title stands in, so the menu stays reachable without an image.
      button.image = nil
      button.title = "\u{203D}"
      drawnState = nil
      drawingProblem = "The tray icon could not be drawn: \(error)"
    }
    button.setAccessibilityLabel(presentation.accessibleDescription)
    // Set only when it says something else: macOS moves a tooltip already
    // showing to the pointer each time it is set, and the daemon's providers
    // are looked at every 30 seconds. Taken away first, so a tooltip with the
    // old text goes instead of moving.
    if button.toolTip != presentation.accessibleDescription {
      button.toolTip = nil
      button.toolTip = presentation.accessibleDescription
    }
  }
}
