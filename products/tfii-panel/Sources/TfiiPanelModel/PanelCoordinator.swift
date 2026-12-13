// What the tray menu's commands do, and the state the tray and the panel
// show between them, kept apart from AppKit so it is tested with doubles.
// The interface layer only draws what this decides.

import TfiiPanelCore

/// The system's login item for this app: SMAppService in the interface
/// layer, a double in tests.
@MainActor
public protocol LoginItemControl: AnyObject {
  func state() -> StartAtLoginState
  /// Asks for the change; returns nil when made, or the system's reason.
  func set(enabled: Bool) -> String?
}

/// The themes the menu offers: the built in ones, then the user's.
public struct ThemeCatalogue: Sendable {
  public let themes: [LoadedTheme]

  public init(builtIn: [LoadedTheme], user: [LoadedTheme]) {
    themes = builtIn + user
  }

  public var names: [String] {
    themes.map { loadedTheme in loadedTheme.theme.name }
  }

  private var defaultTheme: LoadedTheme? {
    themes.first { loadedTheme in loadedTheme.theme.name == BuiltInTheme.defaultTheme.name }
  }

  /// The named theme, or Thyme with the reason when there is none by that
  /// name, such as a user theme since removed or refused.
  public func theme(named name: String) -> (LoadedTheme, String?) {
    if let found = themes.first(where: { loadedTheme in loadedTheme.theme.name == name }) {
      return (found, nil)
    }
    // Thyme is bundled and is checked loadable by test, so it is present
    // whenever the panel has started; the first theme stands in otherwise.
    let fallback = defaultTheme ?? themes[0]
    return (
      fallback, "The theme \(name) is not available, so \(fallback.theme.name) is used"
    )
  }
}

@MainActor
public final class PanelCoordinator {
  /// The drawn panel is WE14's (tracker T17); until it is built, choosing
  /// it keeps the native panel and says so.
  public static let drawnPanelNotBuiltNotice =
    "The drawn panel is not built yet, so the native panel is shown"

  public let viewModel: PanelViewModel
  public private(set) var settings: PanelSettings
  public private(set) var currentTheme: LoadedTheme
  public private(set) var linkState: DaemonLinkState = .connecting
  public private(set) var trigger = SummonTrigger.standard
  /// Called when a different theme is chosen, for the view to restyle.
  public var onThemeChange: ((LoadedTheme) -> Void)?
  /// Called whenever anything the tray shows may have changed.
  public var onTrayChange: (() -> Void)?

  private let settingsStore: PanelSettingsStore
  private let loginItem: any LoginItemControl
  private let catalogue: ThemeCatalogue
  private let quit: () -> Void
  private let log: PanelLog
  private var settingsProblems: [String]
  private var themeProblem: String?
  private var loginProblem: String?
  /// Problems the interface layer finds, such as a missing Accessibility
  /// grant or a chord that could not be registered.
  private var interfaceProblems: [String] = []
  private var triggerNotices: [String] = []

  public init(
    viewModel: PanelViewModel, settingsStore: PanelSettingsStore,
    loginItem: any LoginItemControl, themes: ThemeCatalogue, quit: @escaping () -> Void,
    log: PanelLog
  ) {
    self.viewModel = viewModel
    self.settingsStore = settingsStore
    self.loginItem = loginItem
    catalogue = themes
    self.quit = quit
    self.log = log
    let loaded = settingsStore.load()
    settings = loaded.settings
    settingsProblems = loaded.problems
    let (chosen, problem) = themes.theme(named: loaded.settings.themeName)
    currentTheme = chosen
    themeProblem = problem
    publishNotices()
  }

  public func perform(_ command: TrayMenuCommand) async {
    switch command {
    case .search:
      await viewModel.summon(by: .trayMenu)
    case .choosePanelStyle(let style):
      settings.panelStyle = style
      settingsStore.save(settings)
    case .chooseTheme(let name):
      chooseTheme(named: name)
    case .setStartAtLogin(let enabled):
      if let refusal = loginItem.set(enabled: enabled) {
        loginProblem = "Start at login could not be changed: \(refusal)"
        log.record("start_at_login_refused", ["enabled": "\(enabled)"])
      } else {
        loginProblem = nil
      }
    case .quit:
      quit()
      return
    }
    publishNotices()
  }

  public func setLinkState(_ state: DaemonLinkState) {
    linkState = state
    onTrayChange?()
  }

  public func setTrigger(_ newTrigger: SummonTrigger) {
    trigger = newTrigger
    onTrayChange?()
  }

  /// Resolves the configured trigger and interval: a refusal is shown, and
  /// a clash warning is shown once and remembered so later starts do not
  /// repeat it (section 13).
  @discardableResult
  public func setUpTrigger() -> TriggerSetupOutcome {
    let outcome = TriggerSetup.resolve(settings)
    trigger = outcome.trigger
    triggerNotices = outcome.problems + outcome.warningsToShow
    if let remembered = outcome.triggerTextToRemember {
      settings.lastWarnedTriggerText = remembered
      settingsStore.save(settings)
    }
    publishNotices()
    return outcome
  }

  public func setInterfaceProblems(_ problems: [String]) {
    interfaceProblems = problems
    publishNotices()
  }

  public func trayInputs() -> TrayMenuInputs {
    TrayMenuInputs(
      linkState: linkState, trigger: trigger, panelStyle: settings.panelStyle,
      themeNames: catalogue.names, currentThemeName: currentTheme.theme.name,
      startAtLogin: loginItem.state(),
      standingProblems: interfaceProblems + [loginProblem].compactMap { problem in problem })
  }

  private func chooseTheme(named name: String) {
    let (chosen, problem) = catalogue.theme(named: name)
    guard problem == nil else {
      themeProblem =
        "The theme \(name) is not available, so \(currentTheme.theme.name) stays in use"
      return
    }
    themeProblem = nil
    let changed = chosen.theme != currentTheme.theme
    currentTheme = chosen
    settings.themeName = chosen.theme.name
    settingsStore.save(settings)
    if changed {
      onThemeChange?(chosen)
    }
  }

  /// The panel shows every standing problem; the tray shows those that stop
  /// a summon or a setting from working (`trayInputs`).
  private func publishNotices() {
    var notices = interfaceProblems + settingsProblems + triggerNotices
    if let themeProblem {
      notices.append(themeProblem)
    }
    let warnings = currentTheme.warnings
    if !warnings.isEmpty {
      notices.append(
        "The theme \(currentTheme.theme.name) is applied below the contrast it needs: "
          + warnings.map(\.description).joined(separator: "; "))
    }
    if let loginProblem {
      notices.append(loginProblem)
    }
    if settings.panelStyle == .drawn {
      notices.append(Self.drawnPanelNotBuiltNotice)
    }
    viewModel.setStandingNotices(notices)
    onTrayChange?()
  }
}
