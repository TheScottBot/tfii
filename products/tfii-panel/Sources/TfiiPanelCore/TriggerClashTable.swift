// The known clashes (section 13, WF5): triggers that macOS or a common
// application is known to bind. Configuration warns, naming the clash, and
// still accepts the trigger, because the person may have turned that binding
// off. Registration cannot detect a clash (experiment 8 registered Command and
// Space and Option and Space without error while Spotlight and ChatGPT also
// reacted), so this table is the only warning there is.
//
// The macOS entries are copied from the Plan record's clash table for the
// author's applications and experiment 8
// (shared/docs/evaluation/ACTUAL_CONTRACT_EVALUATION.md); each entry notes its
// source there. The Plan record's Fn or Globe row (macOS dictation) is left
// out: Fn is not a modifier any trigger can name. The Windows table is filled
// by WE12 from experiment 12. Until then a lookup on Windows says plainly that
// no table exists, rather than returning an empty list that would read as no
// clash (datum 0.15).

/// The platform a clash table describes.
public enum TriggerPlatform: String, CaseIterable, Sendable, Hashable {
  case macOS
  case windows
}

/// Which triggers a clash covers.
public enum TriggerClashPattern: Sendable, Hashable {
  /// A double tap of either side of the family. Every double tap in the Plan
  /// record is documented for either side, or for a side the person chooses,
  /// so both sides warn.
  case doubleTapOfEitherSide(ModifierFamily)
  /// Exactly this chord: the same modifiers and the same key.
  case chord(KeyChord)
}

/// One known binding that a summon trigger would share.
public struct TriggerClash: Sendable, Hashable {
  public let pattern: TriggerClashPattern
  /// The feature that binds the trigger, named for the person.
  public let boundBy: String
  /// Whether the binding is on by default, and how it can be changed.
  public let howBound: String
  /// Where the Plan record found it.
  public let source: String

  public func matches(_ trigger: SummonTrigger) -> Bool {
    switch (pattern, trigger) {
    case (.doubleTapOfEitherSide(let family), .doubleTap(let modifier)):
      modifier.family == family
    case (.chord(let clashingChord), .chord(let chord)):
      clashingChord == chord
    default:
      false
    }
  }

  /// The warning shown when the configured trigger clashes, naming the trigger
  /// and what else binds it.
  public func warning(for trigger: SummonTrigger) -> String {
    "The summon trigger \(trigger.configurationText) is also bound by \(boundBy) "
      + "(\(howBound)); both may react. It is accepted, in case that binding is turned off."
  }
}

/// The clash tables, one per platform.
public enum TriggerClashTable {
  /// The platform's table, or nil when no table exists for it yet.
  public static func entries(on platform: TriggerPlatform) -> [TriggerClash]? {
    switch platform {
    case .macOS: macOSEntries
    case .windows: nil
    }
  }

  /// Every entry on the platform that covers the trigger, in table order, or a
  /// statement that the platform has no table to check against.
  public static func clashes(of trigger: SummonTrigger, on platform: TriggerPlatform)
    -> TriggerClashCheck
  {
    guard let platformEntries = entries(on: platform) else { return .noTable(platform) }
    return .checked(platformEntries.filter { entry in entry.matches(trigger) })
  }

  private static let claudeQuickEntryArticle =
    "Claude support article, Use quick entry with Claude Desktop on Mac"
  private static let jetBrainsKeymap =
    "JetBrains macOS default keymap, read for the Plan record clash table"

  private static let macOSEntries: [TriggerClash] = [
    TriggerClash(
      pattern: .doubleTapOfEitherSide(.option),
      boundBy: "Claude desktop quick entry",
      howBound: "on by default; Claude desktop can use option+space instead",
      source: "\(claudeQuickEntryArticle); seen to react in experiment 7"),
    TriggerClash(
      pattern: .doubleTapOfEitherSide(.shift),
      boundBy: "JetBrains IDEs, Search Everywhere",
      howBound: "on by default; JetBrains can disable double modifier key shortcuts",
      source: jetBrainsKeymap),
    TriggerClash(
      pattern: .doubleTapOfEitherSide(.control),
      boundBy: "JetBrains IDEs, Run Anything",
      howBound: "on by default; JetBrains can disable double modifier key shortcuts",
      source: jetBrainsKeymap),
    TriggerClash(
      pattern: .doubleTapOfEitherSide(.command),
      boundBy: "macOS Type to Siri or Siri",
      howBound: "an option in Apple Intelligence and Siri settings, for either Command key",
      source: "third party guides and Apple Community posts only; no Apple Support page found"),
    TriggerClash(
      pattern: .chord(KeyChord(tableModifiers: [.command], key: .space)),
      boundBy: "macOS Spotlight",
      howBound: "on by default; changeable in Keyboard Shortcuts settings",
      source: "experiment 8: Command and Space also opened Spotlight"),
    TriggerClash(
      pattern: .chord(KeyChord(tableModifiers: [.option], key: .space)),
      boundBy: "ChatGPT",
      howBound: "the ChatGPT application's shortcut for its mini window",
      source: "experiment 8: Option and Space also opened the ChatGPT mini window"),
    TriggerClash(
      pattern: .chord(KeyChord(tableModifiers: [.option], key: .space)),
      boundBy: "Claude desktop quick entry",
      howBound: "offered by Claude desktop instead of the double tap of Option",
      source: "\(claudeQuickEntryArticle); Plan record clash table notes"),
  ]
}

/// The result of checking a trigger against a platform's clash table.
public enum TriggerClashCheck: Sendable, Hashable {
  /// The table was checked; these entries cover the trigger, possibly none.
  case checked([TriggerClash])
  /// No clash table exists for the platform yet, so clashes are unknown.
  case noTable(TriggerPlatform)

  /// The clashes found; empty both when none were found and when there was
  /// no table, so read `absenceNotice` to tell those apart.
  public var clashes: [TriggerClash] {
    switch self {
    case .checked(let found): found
    case .noTable: []
    }
  }

  /// A sentence saying no table exists, shown and logged at start, or nil when
  /// the table was checked.
  public var absenceNotice: String? {
    switch self {
    case .checked: nil
    case .noTable(let platform):
      "No clash table exists yet for \(platform.rawValue), so the summon trigger cannot be "
        + "checked against bindings other applications are known to use."
    }
  }
}
