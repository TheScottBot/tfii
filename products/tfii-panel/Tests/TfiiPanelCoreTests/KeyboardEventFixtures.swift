// Keyboard event scripts shared by the detector tests. Times are whole
// milliseconds from an arbitrary origin, as the monitor's timestamps are.
// Each event carries the modifiers down once it has happened, as the monitor's
// modifier flags report them; `alsoHeld` names any held besides the event's own.

import TfiiPanelCore

extension KeyboardEvent {
  /// An event whose modifier flags show only its own modifier, if any: the
  /// flags of a script in which nothing else is held.
  init(_ kind: Kind, at timeSinceStartup: Duration) {
    let ownModifierDown: Set<ModifierKey> =
      if case .modifierPressed(let pressedModifier) = kind { [pressedModifier] } else { [] }
    self.init(kind, at: timeSinceStartup, modifiersDown: ownModifierDown)
  }
}

func pressed(
  _ modifier: ModifierKey, atMilliseconds milliseconds: Int, alsoHeld: Set<ModifierKey> = []
) -> KeyboardEvent {
  KeyboardEvent(
    .modifierPressed(modifier), at: .milliseconds(milliseconds),
    modifiersDown: alsoHeld.union([modifier]))
}

func released(
  _ modifier: ModifierKey, atMilliseconds milliseconds: Int, alsoHeld: Set<ModifierKey> = []
) -> KeyboardEvent {
  KeyboardEvent(
    .modifierReleased(modifier), at: .milliseconds(milliseconds),
    modifiersDown: alsoHeld.subtracting([modifier]))
}

func keyPressed(atMilliseconds milliseconds: Int, alsoHeld: Set<ModifierKey> = [])
  -> KeyboardEvent
{
  KeyboardEvent(.keyPressed, at: .milliseconds(milliseconds), modifiersDown: alsoHeld)
}

/// One press and release of a modifier.
func tap(
  _ modifier: ModifierKey,
  pressedAt pressMilliseconds: Int,
  releasedAt releaseMilliseconds: Int,
  alsoHeld: Set<ModifierKey> = []
) -> [KeyboardEvent] {
  [
    pressed(modifier, atMilliseconds: pressMilliseconds, alsoHeld: alsoHeld),
    released(modifier, atMilliseconds: releaseMilliseconds, alsoHeld: alsoHeld),
  ]
}

/// Two taps of a modifier, each held for the same time, pressed at the given
/// moments in the given order.
func doubleTap(
  _ modifier: ModifierKey,
  pressesAt firstPress: Int,
  then secondPress: Int,
  eachHeldFor holdMilliseconds: Int,
  alsoHeld: Set<ModifierKey> = []
) -> [KeyboardEvent] {
  [firstPress, secondPress].flatMap { pressMilliseconds in
    tap(
      modifier, pressedAt: pressMilliseconds, releasedAt: pressMilliseconds + holdMilliseconds,
      alsoHeld: alsoHeld)
  }
}

/// The detector's decision for each event in turn, from a fresh detector.
func decisions(
  watching modifier: ModifierKey,
  interval: DoubleTapInterval = .standard,
  for events: [KeyboardEvent]
) -> [DoubleTapDecision] {
  var detector = DoubleTapDetector(modifier: modifier, interval: interval)
  return events.map { event in detector.observe(event) }
}

/// How many times a fresh detector summons over the events.
func summonCount(
  watching modifier: ModifierKey,
  interval: DoubleTapInterval = .standard,
  for events: [KeyboardEvent]
) -> Int {
  decisions(watching: modifier, interval: interval, for: events)
    .filter { decision in decision == .summon }
    .count
}
