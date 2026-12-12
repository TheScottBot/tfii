// The summon trigger as configuration reads it (section 15): parsed, refused
// with a reason when unparseable, and checked against the platform's clash
// table, whose matches are warnings, never refusals (section 13, WF5).
//
// A clash warning is shown once per trigger, and again only when the trigger
// changes (spec revision 17). The app remembers which trigger it last warned
// about; `warningsToShow(lastWarnedTriggerText:)` makes the decision.

/// A summon trigger read from configuration, with any clash warnings.
public struct SummonTriggerConfiguration: Sendable, Hashable {
  public let trigger: SummonTrigger
  /// The outcome of the clash table lookup, including whether a table existed.
  public let clashCheck: TriggerClashCheck
  /// Every known binding the trigger shares, in clash table order.
  public let clashes: [TriggerClash]
  /// One warning per clash, naming the trigger and what else binds it, or the
  /// single notice that the platform has no clash table; to be shown to the
  /// person and logged.
  public let warnings: [String]

  public init(configurationText: String, platform: TriggerPlatform)
    throws(SummonTriggerRefusal)
  {
    let parsedTrigger = try SummonTrigger(configurationText: configurationText)
    let check = TriggerClashTable.clashes(of: parsedTrigger, on: platform)
    trigger = parsedTrigger
    clashCheck = check
    clashes = check.clashes
    if let absenceNotice = check.absenceNotice {
      warnings = [absenceNotice]
    } else {
      warnings = check.clashes.map { clash in clash.warning(for: parsedTrigger) }
    }
  }

  /// The warnings to show now, given the canonical text of the trigger last
  /// warned about (nil if none has been): all of them when the trigger has
  /// changed since, none when it has not. The comparison is on canonical text,
  /// so rewriting the same chord in another order is not a change.
  public func warningsToShow(lastWarnedTriggerText: String?) -> [String] {
    lastWarnedTriggerText == trigger.configurationText ? [] : warnings
  }
}
