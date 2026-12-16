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
  /// Said when the drawn panel is chosen in a build without it: the app
  /// passes `drawnPanelAvailable`, and a coordinator made without it, as in
  /// a test of the menu alone, keeps the native panel and says so.
  nonisolated public static let drawnPanelNotBuiltNotice =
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
  private let drawnPanelAvailable: Bool
  private let screenReaderRunning: @MainActor () -> Bool
  /// Whether VoiceOver ran at the last decision, so its notice follows it.
  private var screenReaderWasRunning = false
  /// Why the drawn panel could not draw, once it could not.
  private var drawnPanelProblem: String?
  /// Set while the first launch question about Start at login is open.
  private var loginQuestionOpen = false

  public init(
    viewModel: PanelViewModel, settingsStore: PanelSettingsStore,
    loginItem: any LoginItemControl, themes: ThemeCatalogue, quit: @escaping () -> Void,
    log: PanelLog, drawnPanelAvailable: Bool = false,
    screenReaderRunning: @escaping @MainActor () -> Bool = { false }
  ) {
    self.viewModel = viewModel
    self.settingsStore = settingsStore
    self.loginItem = loginItem
    catalogue = themes
    self.quit = quit
    self.log = log
    self.drawnPanelAvailable = drawnPanelAvailable
    self.screenReaderRunning = screenReaderRunning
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
      // Chosen again, the drawn panel is tried again at the next summon.
      drawnPanelProblem = nil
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

  /// The first launch question about Start at login (DM1, T27): asked
  /// only when Start at login is plainly off and the question was not
  /// answered at an earlier launch. When it is already on, that is
  /// remembered without asking; when its state is unknown, such as while
  /// it awaits approval or outside an installed app, nothing is asked or
  /// remembered, so a later launch asks once the state is known. A yes
  /// goes through the menu's own Start at login, so a failure is reported as the menu reports
  /// one. The answer is remembered only once given, so a quit while the
  /// question is open asks again at the next launch. Nothing waits on this:
  /// the trigger, the link and the tray work while the question is open.
  public func askAboutStartAtLoginIfNeverAsked(using presenter: any LoginQuestionPresenter) async {
    guard !settings.loginQuestionAsked, !loginQuestionOpen else { return }
    switch loginItem.state() {
    case .on:
      rememberLoginQuestionAsked()
      return
    case .unknown:
      return
    case .off:
      break
    }
    loginQuestionOpen = true
    let answer = await presenter.ask(.standard)
    loginQuestionOpen = false
    rememberLoginQuestionAsked()
    if answer == .startAtLogin {
      await perform(.setStartAtLogin(true))
    }
  }

  private func rememberLoginQuestionAsked() {
    settings.loginQuestionAsked = true
    settingsStore.save(settings)
  }

  /// The drawn panel could not draw, such as when its font's file cannot
  /// be read: the native panel is shown at each summon, with the reason,
  /// until a panel style is chosen again. The drawn panel logs the failure
  /// by its category; the explanation, which may name a font, is shown and
  /// never logged.
  public func drawnPanelFailed(_ explanation: String) {
    drawnPanelProblem = explanation
    publishNotices()
  }

  /// The panel this summon shows, decided now so a change of the setting,
  /// or VoiceOver starting or stopping, takes effect at the next summon.
  public func panelStyleForSummon() -> PanelStyle {
    let running = screenReaderRunning()
    if running != screenReaderWasRunning {
      screenReaderWasRunning = running
      publishNotices()
    }
    return panelStyleDecision.style
  }

  private var panelStyleDecision: PanelStyleDecision {
    if settings.panelStyle == .drawn, let drawnPanelProblem {
      return PanelStyleDecision(style: .native, notice: drawnPanelProblem)
    }
    return PanelStyleChoice.decide(
      setting: settings.panelStyle, screenReaderRunning: screenReaderWasRunning,
      drawnPanelAvailable: drawnPanelAvailable)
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
    if let styleNotice = panelStyleDecision.notice {
      notices.append(styleNotice)
    }
    viewModel.setStandingNotices(notices)
    onTrayChange?()
  }
}
