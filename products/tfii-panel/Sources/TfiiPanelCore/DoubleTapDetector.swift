// The double tap detector (section 13): a pure state machine, separate from the
// event monitor, so its timing rules are tested without a keyboard. It reads no
// clock; each event carries the monitor's own timestamp.
//
// A double tap is two presses and releases of the configured modifier, the
// second press no later than the interval after the first, each press released
// no later than the interval after it went down, and nothing else pressed from
// the first press to the second release. The summon is reported on the second
// release, because until then a key or modifier pressed during the second hold
// would still turn the taps into a chord, such as Option with a letter.
//
// Which other modifiers are down is read from each event's own flags, never
// remembered from earlier events, so a modifier already held when the detector
// started, or a release the monitor lost, can neither cause a false summon nor
// leave the detector waiting for a release that will never come.

/// One keyboard event as the passive monitor saw it.
public struct KeyboardEvent: Sendable, Hashable {
  public enum Kind: Sendable, Hashable {
    /// One of the eight modifier keys went down.
    case modifierPressed(ModifierKey)
    /// One of the eight modifier keys came up.
    case modifierReleased(ModifierKey)
    /// Any other key went down, including Fn, Caps Lock and a repeat of a held
    /// key. The detector needs to know only that something else was pressed.
    case keyPressed
  }

  public let kind: Kind
  /// The event's timestamp from a monotonic origin, such as `NSEvent.timestamp`
  /// converted with `Duration.seconds(_:)`.
  public let timeSinceStartup: Duration
  /// Every modifier key down once this event has happened, as the event's own
  /// modifier flags report them; on macOS,
  /// `ModifierKey.keysDown(inMacOSDeviceFlags: event.modifierFlags.rawValue)`.
  public let modifiersDown: Set<ModifierKey>

  public init(_ kind: Kind, at timeSinceStartup: Duration, modifiersDown: Set<ModifierKey>) {
    self.kind = kind
    self.timeSinceStartup = timeSinceStartup
    self.modifiersDown = modifiersDown
  }
}

/// What the detector concluded from one event.
public enum DoubleTapDecision: Sendable, Hashable {
  /// The event completed a double tap: summon, or dismiss if already open.
  case summon
  case noSummon
}

/// A pure state machine recognising a double tap of one modifier key.
///
/// Feed it every event the monitor reports, in order, with `observe(_:)`.
/// A tap only counts while no other modifier is down, so a double tap can
/// never be part of a chord. Call `reset()` when the event stream may have
/// lost events, for example after the monitor is reinstalled.
public struct DoubleTapDetector: Sendable {
  public let modifier: ModifierKey
  public let interval: DoubleTapInterval

  private enum Progress: Sendable {
    case waiting
    case firstHeld(firstPressAt: Duration)
    case firstReleased(firstPressAt: Duration)
    case secondHeld(secondPressAt: Duration)
  }

  private var progress = Progress.waiting
  private var latestEventAt: Duration?

  public init(modifier: ModifierKey, interval: DoubleTapInterval = .standard) {
    self.modifier = modifier
    self.interval = interval
  }

  public mutating func observe(_ event: KeyboardEvent) -> DoubleTapDecision {
    let eventAt = event.timeSinceStartup
    // Timestamps from one monitor never run backwards; if they do, the stream
    // cannot be trusted to time a tap, so any tap in progress is dropped.
    if let latestEventAt, eventAt < latestEventAt {
      progress = .waiting
    }
    latestEventAt = eventAt

    let anotherModifierDown = !event.modifiersDown.subtracting([modifier]).isEmpty
    switch event.kind {
    case .modifierPressed(let pressedModifier)
    where pressedModifier == modifier && !anotherModifierDown:
      progress = progressAfterPress(at: eventAt)
      return .noSummon
    case .modifierReleased(let releasedModifier)
    where releasedModifier == modifier && !anotherModifierDown:
      return decideOnRelease(at: eventAt)
    default:
      // Any other key or modifier, or the configured one while another
      // modifier is down, ends the tap in progress.
      progress = .waiting
      return .noSummon
    }
  }

  /// Forgets any tap in progress and the latest timestamp seen.
  public mutating func reset() {
    progress = .waiting
    latestEventAt = nil
  }

  private func progressAfterPress(at pressAt: Duration) -> Progress {
    if case .firstReleased(let firstPressAt) = progress,
      isWithinInterval(from: firstPressAt, to: pressAt)
    {
      return .secondHeld(secondPressAt: pressAt)
    }
    // Anything else, including a second press that came too late, starts a
    // new first tap, so a slow tap followed by a quick double tap still works.
    return .firstHeld(firstPressAt: pressAt)
  }

  private mutating func decideOnRelease(at releaseAt: Duration) -> DoubleTapDecision {
    switch progress {
    case .firstHeld(let firstPressAt) where isWithinInterval(from: firstPressAt, to: releaseAt):
      progress = .firstReleased(firstPressAt: firstPressAt)
      return .noSummon
    case .secondHeld(let secondPressAt)
    where isWithinInterval(from: secondPressAt, to: releaseAt):
      progress = .waiting
      return .summon
    default:
      progress = .waiting
      return .noSummon
    }
  }

  /// True when `end` is no earlier than `start` and no later than the interval
  /// after it. Written so no arithmetic can overflow and trap, whatever
  /// timestamps arrive: the difference of two values of the same sign always
  /// fits, and when `start` is negative, adding the positive interval to it
  /// always fits.
  private func isWithinInterval(from start: Duration, to end: Duration) -> Bool {
    guard end >= start else { return false }
    if start < .zero {
      return end <= start + interval.duration
    }
    return end - start <= interval.duration
  }
}
