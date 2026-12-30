// The monitor's raw events (section 13) turned into the double tap detector's
// events, kept apart from NSEvent so the mapping is tested without a
// keyboard. Which modifiers are down is read from each event's own device
// flags, as the detector requires.

import TfiiPanelCore

/// A modifier, Caps Lock or Function key that changed.
public struct MonitoredModifierChange: Sendable {
  public let virtualKeyCode: UInt16
  public let deviceFlags: UInt
  public let timestampSeconds: Double

  public init(virtualKeyCode: UInt16, deviceFlags: UInt, timestampSeconds: Double) {
    self.virtualKeyCode = virtualKeyCode
    self.deviceFlags = deviceFlags
    self.timestampSeconds = timestampSeconds
  }

  /// The detector's event, or nil for a timestamp no event can carry.
  public var keyboardEvent: KeyboardEvent? {
    guard timestampSeconds.isFinite, timestampSeconds >= 0 else { return nil }
    let time = Duration.seconds(timestampSeconds)
    let modifiersDown = ModifierKey.keysDown(inMacOSDeviceFlags: deviceFlags)
    // Caps Lock and Function are not among the eight modifiers, so they
    // count as another key, which breaks a tap as the rule requires.
    guard let modifier = ModifierKey(macOSVirtualKeyCode: virtualKeyCode) else {
      return KeyboardEvent(.keyPressed, at: time, modifiersDown: modifiersDown)
    }
    let kind: KeyboardEvent.Kind =
      modifiersDown.contains(modifier)
      ? .modifierPressed(modifier) : .modifierReleased(modifier)
    return KeyboardEvent(kind, at: time, modifiersDown: modifiersDown)
  }
}
