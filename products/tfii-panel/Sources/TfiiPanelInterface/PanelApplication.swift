// The panel app: an agent app with no Dock icon (LSUIElement), whose ways
// in are the trigger, the tfii://summon link and the tray menu. Everything
// it decides is in TfiiPanelModel; this file only connects AppKit to it.

import AppKit
import TfiiPanelCore
import TfiiPanelModel
import TfiiProtocol

/// Stands in for the socket when its path cannot be made, so the failure
/// is shown with the reason and logged as a refused path, apart from a
/// daemon that is not running.
struct RefusedConnector: DaemonConnector {
  let explanation: String

  func connect() async throws(TransportFailure) -> any DaemonByteStream {
    throw TransportFailure(explanation: explanation, reason: .socketPathRefused)
  }

  func watchForDaemon() async -> (any DaemonWatch)? { nil }
}

@MainActor
public final class PanelApplicationDelegate: NSObject, NSApplicationDelegate {
  private let log = PanelLog.standardError
  private var client: ReconnectingDaemonClient?
  private var coordinator: PanelCoordinator?
  private var windowController: PanelWindowController?
  private var drawnPanelController: DrawnPanelController?
  private var presenterRouter: PanelPresenterRouter?
  private var statusItem: StatusItemController?
  private var doubleTapMonitor: DoubleTapMonitor?
  private var chordHotKey: ChordHotKey?
  private var linkLedger: SummonLinkLedger
  private var triggerProblem: String?
  private var themeRefusalNotices: [String] = []
  private var displayOptionsObserver: NSObjectProtocol?
  private var appearanceObserver: NSObjectProtocol?
  private var loginQuestion: LoginQuestionWindow?
  private var permissionWindow: PermissionWindow?

  public override init() {
    linkLedger = SummonLinkLedger(log: log)
    super.init()
  }

  public func applicationDidFinishLaunching(_ notification: Foundation.Notification) {
    let connector: any DaemonConnector
    do {
      connector = UnixSocketConnector(
        socketPath: try DaemonSocketPath.forCurrentUser(
          environment: ProcessInfo.processInfo.environment))
    } catch {
      connector = RefusedConnector(explanation: error.explanation)
    }
    // The client name is a constant within the protocol's bounds.
    guard let clientName = try? ClientName("tfii-panel") else { return }
    let client = ReconnectingDaemonClient(
      connector: connector, clientName: clientName,
      sleep: sleepInRealTime, log: log)
    self.client = client

    let themes = loadThemes()
    let viewModel = PanelViewModel(client: client, log: log)
    let coordinator = PanelCoordinator(
      viewModel: viewModel, settingsStore: PanelSettingsStore(storage: UserDefaults.standard),
      loginItem: SystemLoginItem(), themes: themes.catalogue,
      quit: { NSApp.terminate(nil) }, log: log, drawnPanelAvailable: true,
      screenReaderRunning: { NSWorkspace.shared.isVoiceOverEnabled },
      openSettingsPage: { address in
        URL(string: address).map { page in NSWorkspace.shared.open(page) } ?? false
      })
    self.coordinator = coordinator
    let currentStyleSheet = styleSheet(for: coordinator.currentTheme.theme)
    let windowController = PanelWindowController(
      viewModel: viewModel, styleSheet: currentStyleSheet, observesViewModel: false)
    self.windowController = windowController
    let drawnPanelController = DrawnPanelController(
      viewModel: viewModel, styleSheet: currentStyleSheet, log: log)
    self.drawnPanelController = drawnPanelController
    // The native or the drawn panel, chosen at each summon (section 13).
    presenterRouter = PanelPresenterRouter(
      viewModel: viewModel, native: windowController, drawn: drawnPanelController,
      chooseStyle: { [weak coordinator] in coordinator?.panelStyleForSummon() ?? .native },
      reportProblem: { [weak coordinator] problem in coordinator?.drawnPanelFailed(problem) })
    coordinator.onThemeChange = { [weak self] loadedTheme in
      self?.restyle(loadedTheme.theme)
    }
    let target = TrayMenuTarget { [weak coordinator] command in
      Task { await coordinator?.perform(command) }
    }
    let statusItem = StatusItemController(target: target)
    self.statusItem = statusItem
    coordinator.onTrayChange = { [weak self] in
      self?.updateTray()
    }
    // Restyled when the system's increased contrast or reduced transparency
    // setting changes (section 13).
    displayOptionsObserver = NSWorkspace.shared.notificationCenter.addObserver(
      forName: NSWorkspace.accessibilityDisplayOptionsDidChangeNotification, object: nil,
      queue: .main
    ) { [weak self] _ in
      MainActor.assumeIsolated {
        guard let self, let theme = self.coordinator?.currentTheme.theme else { return }
        self.restyle(theme)
      }
    }
    // A user theme's `system` colours follow light and dark, so the tray
    // icon is redrawn when the system appearance changes.
    appearanceObserver = DistributedNotificationCenter.default().addObserver(
      forName: Foundation.Notification.Name("AppleInterfaceThemeChangedNotification"), object: nil,
      queue: .main
    ) { [weak self] _ in
      MainActor.assumeIsolated {
        self?.updateTray()
      }
    }
    themeRefusalNotices = themes.refusals
    installTrigger(coordinator.setUpTrigger())
    updateInterfaceProblems()
    // Asked once, on the first launch (DM1, T27), after the trigger is
    // installed and without waiting for the answer, so the trigger, the
    // link and the tray work while the question is open. The permission is
    // explained after it, never over it.
    let loginQuestion = LoginQuestionWindow()
    self.loginQuestion = loginQuestion
    let permissionWindow = PermissionWindow()
    self.permissionWindow = permissionWindow
    Task {
      await coordinator.askAtLaunch(
        loginQuestion: loginQuestion, permissionExplanation: permissionWindow)
    }
    // The app lives as long as its coordinator and view model, so they are
    // held strongly by these callbacks.
    Task {
      await client.start(
        onLinkStateChange: { state in
          Task { @MainActor in coordinator.setLinkState(state) }
        },
        onThingsChanged: {
          Task { @MainActor in await viewModel.thingsChanged() }
        })
    }
  }

  public func application(_ application: NSApplication, open urls: [URL]) {
    for url in urls {
      if linkLedger.receive(url.absoluteString) == .summon {
        summon(by: .link)
      }
    }
  }

  public func applicationWillTerminate(_ notification: Foundation.Notification) {
    doubleTapMonitor?.stop()
    statusItem?.remove()
  }

  // MARK: Wiring

  private func loadThemes() -> (catalogue: ThemeCatalogue, refusals: [String]) {
    var builtIn: [LoadedTheme] = []
    var refusals: [String] = []
    for builtInTheme in BuiltInTheme.allCases {
      switch PanelResources.loadBuiltInTheme(builtInTheme) {
      case .success(let loadedTheme): builtIn.append(loadedTheme)
      case .failure(let refusal):
        refusals.append("The built in theme \(builtInTheme.name) is refused: \(refusal)")
      }
    }
    let homeDirectory = NSHomeDirectory()
    let user = UserThemeFolder.read(UserThemeFolder.location(homeDirectory: homeDirectory))
    refusals += user.refusals.map(\.explanation)
    if user.filesNotRead > 0 {
      refusals.append(
        "\(user.filesNotRead) theme files were not read: at most \(UserThemeFolder.maximumFiles) are"
      )
    }
    return (ThemeCatalogue(builtIn: builtIn, user: user.themes), refusals)
  }

  private func styleSheet(for theme: Theme) -> PanelStyleSheet {
    let workspace = NSWorkspace.shared
    return PanelStyleSheet(
      theme: theme,
      preferences: ThemeAccessibilityPreferences(
        increasedContrast: workspace.accessibilityDisplayShouldIncreaseContrast,
        reducedTransparency: workspace.accessibilityDisplayShouldReduceTransparency))
  }

  private func restyle(_ theme: Theme) {
    let newStyleSheet = styleSheet(for: theme)
    windowController?.apply(newStyleSheet)
    drawnPanelController?.apply(newStyleSheet)
    presenterRouter?.renderShown()
    updateInterfaceProblems()
    updateTray()
  }

  private func installTrigger(_ setup: TriggerSetupOutcome) {
    switch setup.trigger {
    case .doubleTap(let modifier):
      doubleTapMonitor = DoubleTapMonitor(
        modifier: modifier, interval: setup.interval,
        onSummon: { [weak self] in self?.summon(by: .trigger) },
        onTrustChange: { [weak self] in self?.updateInterfaceProblems() })
    case .chord(let chord):
      do {
        chordHotKey = try ChordHotKey(
          chord: chord, configurationText: setup.trigger.configurationText,
          onPressed: { [weak self] in self?.summon(by: .trigger) })
      } catch {
        triggerProblem = error.text
        log.record("chord_registration_failed", [:])
      }
    }
  }

  /// Problems found here, outside the model, gathered for the coordinator,
  /// which shows them in the panel and the tray.
  private func updateInterfaceProblems() {
    var problems: [String] = []
    if let doubleTapMonitor, doubleTapMonitor.isAccessibilityMissing {
      problems.append(DoubleTapMonitor.accessibilityMissingText)
    }
    if let triggerProblem {
      problems.append(triggerProblem)
    }
    if let drawingProblem = statusItem?.drawingProblem {
      problems.append(drawingProblem)
    }
    if let fontProblem = windowController?.fontProblem {
      problems.append(fontProblem)
    }
    coordinator?.setInterfaceProblems(problems + themeRefusalNotices)
  }

  private func updateTray() {
    guard let coordinator, let statusItem else { return }
    statusItem.update(
      presentation: TrayMenu.presentation(for: coordinator.trayInputs()),
      style: TrayIconStyle(theme: coordinator.currentTheme.theme),
      visible: coordinator.settings.showInTray)
  }

  private func summon(by origin: SummonOrigin) {
    guard let viewModel = coordinator?.viewModel else { return }
    Task { await viewModel.summon(by: origin) }
  }
}
