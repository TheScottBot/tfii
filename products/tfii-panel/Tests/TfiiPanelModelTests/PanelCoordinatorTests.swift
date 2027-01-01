import Foundation
import TfiiPanelCore
import TfiiPanelModel
import TfiiProtocol
import XCTest

/// A login item double recording what was asked.
@MainActor
final class LoginItemDouble: LoginItemControl {
  var current = StartAtLoginState.off
  var refusal: String?
  var requests: [Bool] = []

  func state() -> StartAtLoginState { current }

  func set(enabled: Bool) -> String? {
    requests.append(enabled)
    if let refusal { return refusal }
    current = enabled ? .on : .off
    return nil
  }
}

/// A user theme made from Thyme's file with a new name and any token
/// replaced, loaded as a user's theme is.
func userTheme(named name: String, replacing replacements: [String: String] = [:]) throws
  -> LoadedTheme
{
  var text = try XCTUnwrap(
    String(data: try PanelResources.builtInThemeContents(.thyme), encoding: .utf8))
  text = text.replacingOccurrences(of: "\"name\": \"Thyme\"", with: "\"name\": \"\(name)\"")
  for (token, value) in replacements {
    let pattern = "\"\(token)\": \"#[0-9a-fA-F]{6}\""
    let range = try XCTUnwrap(text.range(of: pattern, options: .regularExpression))
    text.replaceSubrange(range, with: "\"\(token)\": \"\(value)\"")
  }
  return try ThemeLoader.loadUserTheme(fileContents: Data(text.utf8)).get()
}

@MainActor
final class PanelCoordinatorTests: XCTestCase {
  private var client = PanelClientDouble()
  private var storage = InMemorySettingsStorage()
  private var loginItem = LoginItemDouble()
  private var quitCount = 0

  private func makeCoordinator() throws -> PanelCoordinator {
    client = PanelClientDouble()
    storage = InMemorySettingsStorage()
    loginItem = LoginItemDouble()
    quitCount = 0
    let thyme = try PanelResources.loadBuiltInTheme(.thyme).get()
    let system = try PanelResources.loadBuiltInTheme(.system).get()
    let midnight = try userTheme(named: "Midnight")
    return PanelCoordinator(
      viewModel: PanelViewModel(client: client, log: PanelLog { _ in }),
      settingsStore: PanelSettingsStore(storage: storage), loginItem: loginItem,
      themes: ThemeCatalogue(builtIn: [thyme, system], user: [midnight]),
      quit: { [unowned self] in self.quitCount += 1 }, log: PanelLog { _ in })
  }

  /// A coordinator over the test's settings storage with Thyme alone, as
  /// a later start of the app reads them.
  private func restarted(viewModel: PanelViewModel? = nil) throws -> PanelCoordinator {
    try thymeOnlyCoordinator(storage: storage, loginItem: loginItem, viewModel: viewModel)
  }

  func testSearchSummonsThePanelAsTheLinkDoes() async throws {
    let coordinator = try makeCoordinator()
    await coordinator.perform(.search)
    XCTAssertTrue(coordinator.viewModel.isShown)
    await coordinator.viewModel.queryChanged(to: "kept")
    await coordinator.perform(.search)
    XCTAssertTrue(coordinator.viewModel.isShown)
    XCTAssertEqual(coordinator.viewModel.query, "kept")
  }

  func testChoosingAPanelStyleIsSavedAndTheDrawnStyleSaysItIsNotBuiltYet() async throws {
    let coordinator = try makeCoordinator()
    await coordinator.perform(.choosePanelStyle(.drawn))
    XCTAssertEqual(coordinator.settings.panelStyle, .drawn)
    XCTAssertEqual(storage.values["panel_style"] as? String, "drawn")
    XCTAssertEqual(coordinator.trayInputs().panelStyle, .drawn)
    XCTAssertTrue(
      coordinator.viewModel.standingNotices.contains(PanelCoordinator.drawnPanelNotBuiltNotice))
    await coordinator.perform(.choosePanelStyle(.native))
    XCTAssertFalse(
      coordinator.viewModel.standingNotices.contains(PanelCoordinator.drawnPanelNotBuiltNotice))
  }

  func testChoosingAThemeAppliesItSavesItAndTellsTheView() async throws {
    let coordinator = try makeCoordinator()
    var applied: [String] = []
    coordinator.onThemeChange = { loadedTheme in applied.append(loadedTheme.theme.name) }
    await coordinator.perform(.chooseTheme("Midnight"))
    XCTAssertEqual(coordinator.currentTheme.theme.name, "Midnight")
    XCTAssertEqual(storage.values["theme"] as? String, "Midnight")
    XCTAssertEqual(applied, ["Midnight"])
    XCTAssertEqual(coordinator.trayInputs().themeNames, ["Thyme", "System", "Midnight"])
    XCTAssertEqual(coordinator.trayInputs().currentThemeName, "Midnight")
  }

  func testAThemeNoLongerThereIsRefusedAndTheCurrentOneKept() async throws {
    let coordinator = try makeCoordinator()
    await coordinator.perform(.chooseTheme("Vanished"))
    XCTAssertEqual(coordinator.currentTheme.theme.name, "Thyme")
    XCTAssertTrue(
      coordinator.viewModel.standingNotices.contains(
        "The theme Vanished is not available, so Thyme stays in use"))
  }

  func testStartAtLoginAsksTheSystemAndShowsItsAnswer() async throws {
    let coordinator = try makeCoordinator()
    await coordinator.perform(.setStartAtLogin(true))
    XCTAssertEqual(loginItem.requests, [true])
    XCTAssertEqual(coordinator.trayInputs().startAtLogin, .on)
    loginItem.refusal = "the operation could not be completed"
    await coordinator.perform(.setStartAtLogin(false))
    XCTAssertEqual(
      coordinator.trayInputs().standingProblems,
      ["Start at login could not be changed: the operation could not be completed"])
  }

  func testQuitQuitsThePanelAndAsksNothingOfTheDaemon() async throws {
    let coordinator = try makeCoordinator()
    await coordinator.perform(.quit)
    XCTAssertEqual(quitCount, 1)
    XCTAssertEqual(client.searchedQueries, [])
    XCTAssertEqual(client.focusedThings, [])
  }

  func testTheSavedThemeIsUsedAtStartAndAnUnknownOneIsSaidAndThymeUsed() throws {
    storage = InMemorySettingsStorage()
    let thyme = try PanelResources.loadBuiltInTheme(.thyme).get()
    let system = try PanelResources.loadBuiltInTheme(.system).get()
    let catalogue = ThemeCatalogue(builtIn: [thyme, system], user: [])
    let (chosen, problem) = catalogue.theme(named: "System")
    XCTAssertEqual(chosen.theme.name, "System")
    XCTAssertNil(problem)
    let (fallback, missing) = catalogue.theme(named: "Gone")
    XCTAssertEqual(fallback.theme.name, "Thyme")
    XCTAssertEqual(missing, "The theme Gone is not available, so Thyme is used")
  }

  func testAUserThemeBelowContrastIsAppliedWithAWarningNamingThePairAndRatio() async throws {
    let coordinator = try makeCoordinator()
    let faintLoaded = try userTheme(named: "Faint", replacing: ["dim_text": "#202028"])
    let withFaint = PanelCoordinator(
      viewModel: coordinator.viewModel, settingsStore: PanelSettingsStore(storage: storage),
      loginItem: loginItem,
      themes: ThemeCatalogue(
        builtIn: [try PanelResources.loadBuiltInTheme(.thyme).get()], user: [faintLoaded]),
      quit: {}, log: PanelLog { _ in })
    await withFaint.perform(.chooseTheme("Faint"))
    XCTAssertEqual(withFaint.currentTheme.theme.name, "Faint")
    let warning = try XCTUnwrap(
      withFaint.viewModel.standingNotices.first { notice in
        notice.contains("dim_text on panel_fill")
      })
    XCTAssertTrue(
      warning.hasPrefix("The theme Faint is applied below the contrast it needs: "), warning)
    XCTAssertTrue(warning.contains(":1, below 4.5:1"), warning)
  }

  func testAChoiceInTheMenuKeepsTheSettingsEditedByHandSinceTheStart() async throws {
    let coordinator = try makeCoordinator()
    let edited: [String: Any] = [
      "summon_trigger": "option+space", "double_tap_interval_milliseconds": 500,
      "show_in_tray": false, "theme": "Mine",
    ]
    storage.values.merge(edited) { _, new in new }
    await coordinator.perform(.choosePanelStyle(.native))
    XCTAssertEqual(storage.values["panel_style"] as? String, "native")
    XCTAssertEqual(storage.values["summon_trigger"] as? String, "option+space")
    XCTAssertEqual(storage.values["double_tap_interval_milliseconds"] as? Int, 500)
    XCTAssertEqual(storage.values["show_in_tray"] as? Bool, false)
    XCTAssertEqual(storage.values["theme"] as? String, "Mine")
  }

  func testAClashingTriggerIsWarnedOnceAndRemembered() throws {
    let coordinator = try makeCoordinator()
    storage.values["summon_trigger"] = "option+space"
    let reloaded = try restarted(viewModel: coordinator.viewModel)
    let setup = reloaded.setUpTrigger()
    XCTAssertEqual(setup.trigger.configurationText, "option+space")
    XCTAssertEqual(reloaded.trayInputs().trigger, setup.trigger)
    let warning = try XCTUnwrap(setup.warningsToShow.first)
    XCTAssertTrue(reloaded.viewModel.standingNotices.contains(warning))
    XCTAssertEqual(storage.values["last_warned_trigger"] as? String, "option+space")
    let again = try restarted()
    XCTAssertEqual(again.setUpTrigger().warningsToShow, [])
    XCTAssertEqual(again.viewModel.standingNotices, [])
  }

  func testARefusedTriggerIsSaidAndTheStandardOneUsed() throws {
    _ = try makeCoordinator()
    storage.values["summon_trigger"] = "shift+a"
    let reloaded = try restarted()
    let setup = reloaded.setUpTrigger()
    XCTAssertEqual(setup.trigger, .standard)
    XCTAssertEqual(reloaded.viewModel.standingNotices.count, 1)
    let notice = try XCTUnwrap(reloaded.viewModel.standingNotices.first)
    XCTAssertTrue(notice.hasPrefix("The summon trigger in the settings is refused"), notice)
  }
}
