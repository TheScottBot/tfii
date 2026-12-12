// The modifier keys a summon trigger can name. Each one is a family and a side,
// because a double tap must never confuse Left Command with Right Command
// (section 13), while a key chord registered as a system hot key cannot tell
// the sides apart and so names the family only.

/// One of the four modifier families a trigger can use. The raw value is the
/// name a chord uses in configuration, for example `command` in `command+space`.
public enum ModifierFamily: String, CaseIterable, Sendable, Hashable {
  // Declared in the order macOS menus show modifiers, which is also the order
  // a chord's configuration text is written in.
  case control
  case option
  case shift
  case command
}

/// Which side of the keyboard a modifier key is on.
public enum ModifierSide: String, CaseIterable, Sendable, Hashable {
  case left
  case right
}

/// One physical modifier key: a family on one side. The raw value is the name a
/// double tap uses in configuration, for example `right-command` in
/// `double right-command`.
public enum ModifierKey: String, CaseIterable, Sendable, Hashable {
  case leftControl = "left-control"
  case rightControl = "right-control"
  case leftOption = "left-option"
  case rightOption = "right-option"
  case leftShift = "left-shift"
  case rightShift = "right-shift"
  case leftCommand = "left-command"
  case rightCommand = "right-command"

  public var family: ModifierFamily {
    switch self {
    case .leftControl, .rightControl: .control
    case .leftOption, .rightOption: .option
    case .leftShift, .rightShift: .shift
    case .leftCommand, .rightCommand: .command
    }
  }

  public var side: ModifierSide {
    switch self {
    case .leftControl, .leftOption, .leftShift, .leftCommand: .left
    case .rightControl, .rightOption, .rightShift, .rightCommand: .right
    }
  }

  /// The macOS virtual key code of this key, as a flags changed event reports it.
  /// These are the `kVK_` constants of the Carbon `Events.h` header; experiment
  /// 7 saw every one of them from the passive monitor except Right Control,
  /// which it did not try. Kept here, beside the names, so the event monitor in
  /// the app target maps codes to keys from this one table.
  public var macOSVirtualKeyCode: UInt16 {
    switch self {
    case .leftControl: 59
    case .rightControl: 62
    case .leftOption: 58
    case .rightOption: 61
    case .leftShift: 56
    case .rightShift: 60
    case .leftCommand: 55
    case .rightCommand: 54
    }
  }

  /// The modifier key with this macOS virtual key code, or nil for any other
  /// key, including Fn and Caps Lock, which no trigger can name.
  public init?(macOSVirtualKeyCode: UInt16) {
    guard
      let found = ModifierKey.allCases.first(where: { candidate in
        candidate.macOSVirtualKeyCode == macOSVirtualKeyCode
      })
    else { return nil }
    self = found
  }

  /// This key's bit in the device dependent part of a macOS event's modifier
  /// flags (`NSEvent.modifierFlags.rawValue`), which tells the sides apart where
  /// the device independent flags do not. These are the `NX_DEVICE...KEYMASK`
  /// values of the IOKit `IOLLEvent.h` header, macOS 27.2 SDK.
  public var macOSDeviceFlagMask: UInt {
    switch self {
    case .leftControl: 0x0001
    case .rightControl: 0x2000
    case .leftOption: 0x0020
    case .rightOption: 0x0040
    case .leftShift: 0x0002
    case .rightShift: 0x0004
    case .leftCommand: 0x0008
    case .rightCommand: 0x0010
    }
  }

  /// The modifier keys down according to a macOS event's raw modifier flags.
  /// Every other bit, including the device independent family bits, is ignored.
  public static func keysDown(inMacOSDeviceFlags deviceFlags: UInt) -> Set<ModifierKey> {
    Set(allCases.filter { modifier in deviceFlags & modifier.macOSDeviceFlagMask != 0 })
  }
}
