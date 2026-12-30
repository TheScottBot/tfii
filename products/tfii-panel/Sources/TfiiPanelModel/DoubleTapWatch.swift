// The double tap seen from modifier changes and a count of keys pressed
// (section 13). The panel is never given what is typed. macOS counts the keys
// pressed anywhere, not saying which, and the count is read with each modifier
// change: if it moved since the last change, another key was pressed.
//
// The count does not say when a key was pressed, and it is read a little after
// the change it is read for. A key pressed in that moment is counted with
// those pressed before the change. That can only hide a key pressed straight
// after a change, so where the reading came late the key is taken to have been
// pressed on both sides of it: a double tap may then be missed, but a
// modifier with a letter, twice, never summons.

import TfiiPanelCore

public struct DoubleTapWatch: Sendable {
  /// How long after a change the count may be read and a key it shows still be
  /// taken to come before the change. Fingers take longer than this from a
  /// modifier to the letter typed with it. Chosen, not measured.
  public static let promptReading = Duration.milliseconds(30)

  private var detector: DoubleTapDetector
  private var keysPressed: UInt32

  /// Starts afresh from the count as it is now.
  public init(modifier: ModifierKey, interval: DoubleTapInterval, keysPressed: UInt32) {
    detector = DoubleTapDetector(modifier: modifier, interval: interval)
    self.keysPressed = keysPressed
  }

  /// `keysPressed` is the count read for this change, and `readAtSeconds` when
  /// it had been read, on the clock of the change's own timestamp.
  public mutating func observe(
    _ change: MonitoredModifierChange, keysPressed count: UInt32, readAtSeconds: Double
  ) -> DoubleTapDecision {
    // The count is kept as it was for a change that cannot be used, so the
    // next one still shows the key.
    guard let event = change.keyboardEvent else { return .noSummon }
    // Compared only for being the same, since the count starts again at 0.
    let keyWasPressed = count != keysPressed
    keysPressed = count
    let keyPress = KeyboardEvent(
      .keyPressed, at: event.timeSinceStartup, modifiersDown: event.modifiersDown)
    if keyWasPressed {
      _ = detector.observe(keyPress)
    }
    let decision = detector.observe(event)
    if keyWasPressed, !isPrompt(readAtSeconds, after: change.timestampSeconds) {
      _ = detector.observe(keyPress)
    }
    return decision
  }

  private func isPrompt(_ readAtSeconds: Double, after timestampSeconds: Double) -> Bool {
    readAtSeconds - timestampSeconds <= Self.promptReading / .seconds(1)
  }
}
