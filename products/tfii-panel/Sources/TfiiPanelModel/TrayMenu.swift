// The tray icon's menu as data (section 13, Tray icon), so its items, their
// order and the status it states are tested without a menu bar, as Thyme
// keeps its menu (internal/desktop/menu.go). The icon is muted when the
// daemon cannot be reached, a provider reports itself degraded, or a
// standing problem holds; and the status line and the icon's accessible
// description say why, so colour is never the only signal (datum 0.16).

import TfiiPanelCore
import TfiiProtocol

/// The panel's two styles (WD21). Native is the default.
public enum PanelStyle: String, CaseIterable, Sendable {
  case native
  case drawn

  public var menuTitle: String {
    switch self {
    case .native: "Native"
    case .drawn: "Drawn"
    }
  }
}

/// Whether the panel app starts at login, as the system reports it.
public enum StartAtLoginState: Equatable, Sendable {
  case on
  case off
  case unknown(explanation: String)
}

public struct TrayMenuInputs: Sendable {
  public var linkState: DaemonLinkState
  public var trigger: SummonTrigger
  public var panelStyle: PanelStyle
  /// The built in themes, then the user's, in menu order.
  public var themeNames: [String]
  public var currentThemeName: String
  public var startAtLogin: StartAtLoginState
  /// Problems that hold until fixed, such as a missing Accessibility grant
  /// or a chord that could not be registered.
  public var standingProblems: [String]

  public init(
    linkState: DaemonLinkState, trigger: SummonTrigger, panelStyle: PanelStyle,
    themeNames: [String], currentThemeName: String, startAtLogin: StartAtLoginState,
    standingProblems: [String]
  ) {
    self.linkState = linkState
    self.trigger = trigger
    self.panelStyle = panelStyle
    self.themeNames = themeNames
    self.currentThemeName = currentThemeName
    self.startAtLogin = startAtLogin
    self.standingProblems = standingProblems
  }
}

public enum TrayMenuCommand: Equatable, Sendable {
  case search
  /// Opens the window that explains the permission.
  case explainPermission
  case choosePanelStyle(PanelStyle)
  case chooseTheme(String)
  case setStartAtLogin(Bool)
  /// Quits the panel app only, never the daemon (section 13).
  case quit
}

public indirect enum TrayMenuEntry: Equatable, Sendable {
  /// A line of status, shown but not chosen.
  case status(String)
  case separator
  case action(title: String, command: TrayMenuCommand, checked: Bool)
  case submenu(title: String, entries: [TrayMenuEntry])
}

public enum TrayIconState: Equatable, Sendable {
  case active
  case muted
}

public struct TrayPresentation: Equatable, Sendable {
  public let entries: [TrayMenuEntry]
  public let iconState: TrayIconState
  /// The icon's accessible description and tooltip: the product's name with
  /// the status (section 13).
  public let accessibleDescription: String
}

public enum TrayMenu {
  public static let productName = "The fuck is it?"
  /// Shown while the window provider lacks the permission, for every
  /// application or for some.
  public static let explainPermissionTitle = "Choose what tfii can see\u{2026}"

  public static func presentation(for inputs: TrayMenuInputs) -> TrayPresentation {
    let (statusLines, faulted) = status(of: inputs.linkState)
    let allStatusLines = statusLines + inputs.standingProblems
    let permissionEntries: [TrayMenuEntry] =
      WindowPermission(inputs.linkState) == .missing
      ? [.action(title: explainPermissionTitle, command: .explainPermission, checked: false)]
      : []
    let entries: [TrayMenuEntry] =
      allStatusLines.map(TrayMenuEntry.status) + permissionEntries + [
        .separator,
        .action(
          title: "Search (\(inputs.trigger.configurationText))", command: .search, checked: false),
        .separator,
        .submenu(
          title: "Panel style",
          entries: PanelStyle.allCases.map { style in
            .action(
              title: style.menuTitle, command: .choosePanelStyle(style),
              checked: style == inputs.panelStyle)
          }),
        .submenu(
          title: "Theme",
          entries: inputs.themeNames.map { name in
            .action(
              title: name, command: .chooseTheme(name), checked: name == inputs.currentThemeName)
          }),
        startAtLoginEntry(inputs.startAtLogin),
        .separator,
        .action(title: "Quit", command: .quit, checked: false),
      ]
    let muted = faulted || !inputs.standingProblems.isEmpty
    return TrayPresentation(
      entries: entries, iconState: muted ? .muted : .active,
      accessibleDescription: "\(productName), " + allStatusLines.joined(separator: "; "))
  }

  private static func startAtLoginEntry(_ state: StartAtLoginState) -> TrayMenuEntry {
    switch state {
    case .on:
      .action(title: "Start at login", command: .setStartAtLogin(false), checked: true)
    case .off:
      .action(title: "Start at login", command: .setStartAtLogin(true), checked: false)
    case .unknown(let explanation):
      .action(
        title: "Start at login (unknown: \(explanation))", command: .setStartAtLogin(true),
        checked: false)
    }
  }

  /// The status lines, and whether any states a fault.
  private static func status(of linkState: DaemonLinkState) -> ([String], Bool) {
    switch linkState {
    case .connecting:
      return (["Connecting to tfiid"], false)
    case .unreachable(let explanation):
      return (["tfiid cannot be reached: \(explanation)"], true)
    case .connected(nil):
      return (["tfiid is connected", "Its providers could not be read"], true)
    case .connected(let providers?):
      guard !providers.isEmpty else {
        return (["tfiid is connected", "No providers are connected"], false)
      }
      var lines = ["tfiid is connected"]
      var faulted = false
      for provider in providers {
        let name = ProviderText.displayable(provider.displayName.value)
        let sessions = provider.sessions.elements
        if sessions.isEmpty {
          // Enabled but not running, such as the browser bridge with no
          // browser open: said, but no fault.
          lines.append("\(name): not connected")
        }
        for session in sessions {
          let label =
            sessions.count == 1
            ? name : "\(name), \(ProviderText.displayable(session.instanceLabel.value))"
          switch session.status {
          case .healthy:
            lines.append("\(label): working")
          case .degraded(let reason, let detail):
            faulted = true
            let detailText = detail.map { text in ProviderText.displayable(text.value) } ?? ""
            lines.append(
              "\(label): degraded, \(ReasonText.degraded(reason))"
                + (detailText.isEmpty ? "" : " (\(detailText))"))
          }
        }
      }
      return (lines, faulted)
    }
  }
}
