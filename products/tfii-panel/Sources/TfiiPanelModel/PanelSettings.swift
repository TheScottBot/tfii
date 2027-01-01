// The panel's settings (sections 13 and 15) and their storage.
//
// # Seam
//
// Section 15 names one configuration file in the user's Application Support
// folder, but its format and key names are not settled, as the daemon's own
// configuration records. Until they are, the panel keeps its settings in its
// own user defaults under the names below, which are section 13's names
// where it gives one (`show_in_tray`). The file reader, when it comes, fills
// this same type and nothing else changes. Values are checked on every read,
// since anything can write a user default.

import Foundation
import TfiiPanelCore

/// Key value storage the settings are kept in.
public protocol PanelSettingsStorage: AnyObject {
  func object(forKey key: String) -> Any?
  func set(_ value: Any?, forKey key: String)
}

extension UserDefaults: PanelSettingsStorage {}

public struct PanelSettings: Equatable, Sendable {
  public static let defaults = PanelSettings()

  public var triggerText = SummonTrigger.standard.configurationText
  public var doubleTapIntervalMilliseconds = DoubleTapInterval.standard.milliseconds
  public var themeName = BuiltInTheme.defaultTheme.name
  public var panelStyle = PanelStyle.native
  public var showInTray = true
  /// The trigger last warned about, so a clash is warned of once per trigger.
  public var lastWarnedTriggerText: String?
  /// Whether the first launch question about Start at login was answered,
  /// or found needless because Start at login was already on (DM1, T27).
  public var loginQuestionAsked = false
  /// Whether the window that explains the permission has opened by itself.
  public var permissionExplained = false
}

public struct LoadedPanelSettings: Sendable {
  public let settings: PanelSettings
  /// Each value refused, naming the setting and the value used instead.
  public let problems: [String]
}

public struct PanelSettingsStore {
  /// The longest text setting read. A theme name is at most 64 characters
  /// of up to four bytes, and a trigger at most 64 bytes; anything longer is
  /// refused before it is looked at.
  public static let maximumTextBytes = 256

  /// Each setting, by the name it is stored under.
  public enum Key: String, CaseIterable {
    case trigger = "summon_trigger"
    case interval = "double_tap_interval_milliseconds"
    case theme
    case panelStyle = "panel_style"
    case showInTray = "show_in_tray"
    case lastWarnedTrigger = "last_warned_trigger"
    case loginQuestionAsked = "login_question_asked"
    case permissionExplained = "permission_explained"
  }

  private let storage: any PanelSettingsStorage

  public init(storage: any PanelSettingsStorage) {
    self.storage = storage
  }

  public func load() -> LoadedPanelSettings {
    var settings = PanelSettings.defaults
    var problems: [String] = []
    func text(_ key: Key, default fallback: String) -> String? {
      guard let stored = storage.object(forKey: key.rawValue) else { return nil }
      guard let storedText = stored as? String else {
        problems.append("The setting \(key.rawValue) is not text, so \(fallback) is used")
        return nil
      }
      guard storedText.utf8.count <= Self.maximumTextBytes else {
        problems.append(
          "The setting \(key.rawValue) is longer than \(Self.maximumTextBytes) bytes, so \(fallback) is used"
        )
        return nil
      }
      return storedText
    }
    if let trigger = text(.trigger, default: settings.triggerText) {
      settings.triggerText = trigger
    }
    if let theme = text(.theme, default: settings.themeName) {
      settings.themeName = theme
    }
    if let styleText = text(.panelStyle, default: settings.panelStyle.rawValue) {
      if let style = PanelStyle(rawValue: styleText) {
        settings.panelStyle = style
      } else {
        problems.append(
          "The setting \(Key.panelStyle.rawValue) is not native or drawn, so \(settings.panelStyle.rawValue) is used"
        )
      }
    }
    func flag(_ key: Key, default fallback: Bool) -> Bool {
      guard let stored = storage.object(forKey: key.rawValue) else { return fallback }
      if let value = stored as? Bool, Self.isBoolean(stored) {
        return value
      }
      problems.append("The setting \(key.rawValue) is not true or false, so \(fallback) is used")
      return fallback
    }
    settings.showInTray = flag(.showInTray, default: settings.showInTray)
    if let stored = storage.object(forKey: Key.interval.rawValue) {
      if let milliseconds = stored as? Int, !Self.isBoolean(stored) {
        settings.doubleTapIntervalMilliseconds = milliseconds
      } else {
        problems.append(
          "The setting \(Key.interval.rawValue) is not a whole number, so \(settings.doubleTapIntervalMilliseconds) is used"
        )
      }
    }
    if let lastWarned = text(.lastWarnedTrigger, default: "no earlier warning") {
      settings.lastWarnedTriggerText = lastWarned
    }
    settings.loginQuestionAsked = flag(.loginQuestionAsked, default: settings.loginQuestionAsked)
    settings.permissionExplained = flag(.permissionExplained, default: settings.permissionExplained)
    return LoadedPanelSettings(settings: settings, problems: problems)
  }

  /// Stores one setting and leaves every other as it is, since the others
  /// may have been edited by hand since the panel read them (section 15).
  public func save(_ key: Key, of settings: PanelSettings) {
    let value: Any? =
      switch key {
      case .trigger: settings.triggerText
      case .interval: settings.doubleTapIntervalMilliseconds
      case .theme: settings.themeName
      case .panelStyle: settings.panelStyle.rawValue
      case .showInTray: settings.showInTray
      case .lastWarnedTrigger: settings.lastWarnedTriggerText
      case .loginQuestionAsked: settings.loginQuestionAsked
      case .permissionExplained: settings.permissionExplained
      }
    storage.set(value, forKey: key.rawValue)
  }

  /// A user default written as a number reads as a Bool too, and one written
  /// as a Bool reads as a number, so the stored type is checked itself.
  private static func isBoolean(_ stored: Any) -> Bool {
    guard let number = stored as? NSNumber else { return stored is Bool }
    return CFGetTypeID(number) == CFBooleanGetTypeID()
  }
}

/// The trigger and interval to use, from the settings: parsed by
/// TfiiPanelCore's own rules, which own every refusal (datum 0.7).
public struct TriggerSetupOutcome: Sendable {
  public let trigger: SummonTrigger
  public let interval: DoubleTapInterval
  /// Clash warnings due now: once per trigger (revision 17).
  public let warningsToShow: [String]
  /// A refused trigger or interval, naming what is used instead.
  public let problems: [String]
  /// The trigger to remember as warned about, when warnings were shown.
  public let triggerTextToRemember: String?
}

public enum TriggerSetup {
  public static func resolve(_ settings: PanelSettings) -> TriggerSetupOutcome {
    var problems: [String] = []
    let interval: DoubleTapInterval
    do {
      interval = try DoubleTapInterval(milliseconds: settings.doubleTapIntervalMilliseconds)
    } catch {
      interval = .standard
      problems.append(
        "The double tap interval in the settings is refused: \(error.explanation), so "
          + "\(DoubleTapInterval.standard.milliseconds) milliseconds is used")
    }
    do {
      let configuration = try SummonTriggerConfiguration(
        configurationText: settings.triggerText, platform: .macOS)
      let warnings = configuration.warningsToShow(
        lastWarnedTriggerText: settings.lastWarnedTriggerText)
      return TriggerSetupOutcome(
        trigger: configuration.trigger, interval: interval, warningsToShow: warnings,
        problems: problems,
        triggerTextToRemember: warnings.isEmpty ? nil : configuration.trigger.configurationText)
    } catch {
      problems.append(
        "The summon trigger in the settings is refused: \(error.explanation), so "
          + "\(SummonTrigger.standard.configurationText) is used")
      return TriggerSetupOutcome(
        trigger: .standard, interval: interval, warningsToShow: [], problems: problems,
        triggerTextToRemember: nil)
    }
  }
}
