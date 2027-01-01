import Foundation
import TfiiPanelCore
import TfiiPanelModel
import XCTest

/// Key value storage held in memory, standing in for the user defaults.
final class InMemorySettingsStorage: PanelSettingsStorage, @unchecked Sendable {
  var values: [String: Any] = [:]

  func object(forKey key: String) -> Any? { values[key] }
  func set(_ value: Any?, forKey key: String) { values[key] = value }
}

final class PanelSettingsTests: XCTestCase {
  func testNothingStoredGivesTheSpecifiedDefaults() {
    let loaded = PanelSettingsStore(storage: InMemorySettingsStorage()).load()
    XCTAssertEqual(loaded.problems, [])
    XCTAssertEqual(loaded.settings.triggerText, "double right-command")
    XCTAssertEqual(loaded.settings.doubleTapIntervalMilliseconds, 350)
    XCTAssertEqual(loaded.settings.themeName, "Thyme")
    XCTAssertEqual(loaded.settings.panelStyle, .native)
    XCTAssertTrue(loaded.settings.showInTray)
    XCTAssertNil(loaded.settings.lastWarnedTriggerText)
    XCTAssertFalse(loaded.settings.loginQuestionAsked)
  }

  func testWhatIsSavedIsLoadedBack() {
    let storage = InMemorySettingsStorage()
    let store = PanelSettingsStore(storage: storage)
    var settings = PanelSettings.defaults
    settings.triggerText = "option+space"
    settings.doubleTapIntervalMilliseconds = 400
    settings.themeName = "System"
    settings.panelStyle = .drawn
    settings.showInTray = false
    settings.lastWarnedTriggerText = "option+space"
    settings.loginQuestionAsked = true
    settings.permissionExplained = true
    for key in PanelSettingsStore.Key.allCases {
      store.save(key, of: settings)
    }
    XCTAssertEqual(store.load().settings, settings)
    XCTAssertEqual(storage.values["login_question_asked"] as? Bool, true)
    XCTAssertEqual(storage.values["permission_explained"] as? Bool, true)
    XCTAssertEqual(storage.values["show_in_tray"] as? Bool, false)
    XCTAssertEqual(storage.values["panel_style"] as? String, "drawn")
  }

  func testAValueOfTheWrongTypeOrOutOfRangeIsReportedAndTheDefaultUsed() {
    let storage = InMemorySettingsStorage()
    storage.values = [
      "panel_style": "sideways", "show_in_tray": "yes", "double_tap_interval_milliseconds": "fast",
      "theme": 7,
    ]
    let loaded = PanelSettingsStore(storage: storage).load()
    XCTAssertEqual(loaded.settings, PanelSettings.defaults)
    XCTAssertEqual(
      loaded.problems,
      [
        "The setting theme is not text, so Thyme is used",
        "The setting panel_style is not native or drawn, so native is used",
        "The setting show_in_tray is not true or false, so true is used",
        "The setting double_tap_interval_milliseconds is not a whole number, so 350 is used",
      ])
  }

  func testALoginQuestionFlagThatIsNotTrueOrFalseIsReportedAndTheQuestionAsked() {
    let storage = InMemorySettingsStorage()
    storage.values = ["login_question_asked": 1]
    let loaded = PanelSettingsStore(storage: storage).load()
    XCTAssertFalse(loaded.settings.loginQuestionAsked)
    XCTAssertEqual(
      loaded.problems,
      ["The setting login_question_asked is not true or false, so false is used"])
  }

  func testAnOverlongTextSettingIsRefusedBeforeItIsRead() {
    let storage = InMemorySettingsStorage()
    storage.values = [
      "theme": String(repeating: "t", count: PanelSettingsStore.maximumTextBytes + 1)
    ]
    let loaded = PanelSettingsStore(storage: storage).load()
    XCTAssertEqual(loaded.settings.themeName, "Thyme")
    XCTAssertEqual(
      loaded.problems,
      [
        "The setting theme is longer than \(PanelSettingsStore.maximumTextBytes) bytes, so Thyme is used"
      ])
  }
}

/// The interval's own explanation, read from the parser so the test never
/// restates its words (datum 0.7).
enum DoubleTapIntervalRefusalExplanation {
  static var forFive: String {
    do {
      _ = try DoubleTapInterval(milliseconds: 5)
      return "accepted"
    } catch {
      return error.explanation
    }
  }
}

final class TriggerSetupTests: XCTestCase {
  func testTheDefaultTriggerWarnsOnceOfItsClashAndAsksToRememberIt() {
    let first = TriggerSetup.resolve(PanelSettings.defaults)
    XCTAssertEqual(first.trigger, .standard)
    XCTAssertEqual(first.interval, .standard)
    XCTAssertEqual(first.problems, [])
    XCTAssertEqual(first.warningsToShow.count, 1)
    XCTAssertTrue(first.warningsToShow[0].contains("Siri"))
    XCTAssertEqual(first.triggerTextToRemember, "double right-command")

    var remembered = PanelSettings.defaults
    remembered.lastWarnedTriggerText = first.triggerTextToRemember
    let again = TriggerSetup.resolve(remembered)
    XCTAssertEqual(again.warningsToShow, [])
    XCTAssertNil(again.triggerTextToRemember)
  }

  func testAChangedTriggerWarnsAgain() {
    var settings = PanelSettings.defaults
    settings.lastWarnedTriggerText = "double right-command"
    settings.triggerText = "command+space"
    let changed = TriggerSetup.resolve(settings)
    XCTAssertTrue(changed.warningsToShow.contains { warning in warning.contains("Spotlight") })
    XCTAssertEqual(changed.triggerTextToRemember, "command+space")
  }

  func testARefusedTriggerIsShownAndTheStandardOneKept() {
    var settings = PanelSettings.defaults
    settings.triggerText = "shift+a"
    let refused = TriggerSetup.resolve(settings)
    XCTAssertEqual(refused.trigger, .standard)
    XCTAssertEqual(refused.problems.count, 1)
    let refusal = refused.problems.first ?? ""
    XCTAssertTrue(refusal.hasPrefix("The summon trigger in the settings is refused: "), refusal)
    XCTAssertTrue(refusal.hasSuffix(", so double right-command is used"), refusal)
  }

  func testARefusedIntervalKeepsTheStandardInterval() {
    var settings = PanelSettings.defaults
    settings.doubleTapIntervalMilliseconds = 5
    let refused = TriggerSetup.resolve(settings)
    XCTAssertEqual(refused.interval, .standard)
    XCTAssertEqual(
      refused.problems,
      [
        "The double tap interval in the settings is refused: "
          + DoubleTapIntervalRefusalExplanation.forFive + ", so 350 milliseconds is used"
      ])
  }
}
