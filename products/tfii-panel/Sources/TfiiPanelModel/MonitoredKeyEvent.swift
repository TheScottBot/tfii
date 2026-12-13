// The passive monitor's raw events (section 13) turned into the double tap
// detector's events, kept apart from NSEvent so the mapping is tested
// without a keyboard. Which modifiers are down is read from each event's own
// device flags, as the detector requires.

import TfiiPanelCore

public enum MonitoredKeyEvent: Sendable {
  /// A modifier, Caps Lock or Function key changed.
  case flagsChanged(virtualKeyCode: UInt16, deviceFlags: UInt, timestampSeconds: Double)
  /// Any other key went down.
  case keyDown(deviceFlags: UInt, timestampSeconds: Double)

  /// The detector's event, or nil for a timestamp no event can carry.
  public var keyboardEvent: KeyboardEvent? {
    switch self {
    case .flagsChanged(let virtualKeyCode, let deviceFlags, let timestampSeconds):
      guard let time = Self.time(timestampSeconds) else { return nil }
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
    case .keyDown(let deviceFlags, let timestampSeconds):
      guard let time = Self.time(timestampSeconds) else { return nil }
      return KeyboardEvent(
        .keyPressed, at: time, modifiersDown: ModifierKey.keysDown(inMacOSDeviceFlags: deviceFlags))
    }
  }

  private static func time(_ seconds: Double) -> Duration? {
    guard seconds.isFinite, seconds >= 0 else { return nil }
    return .seconds(seconds)
  }
}
