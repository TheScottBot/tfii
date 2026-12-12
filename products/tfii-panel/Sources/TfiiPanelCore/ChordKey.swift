// The keys a key chord can combine with its modifiers. The raw value of each
// case is its name in configuration text; this enumeration is the one table
// both the parser and the encoder read (datum 0.7).
//
// Names are lower case ASCII, with a hyphen between words. Letters and digits
// are named by themselves, function keys f1 to f20, and every other key by a
// word, because a bare punctuation character such as `+` would collide with the
// grammar. Names follow the ANSI US layout: a key is named for what it types
// there, whatever the person's layout, because a hot key is registered by its
// position (its virtual key code), not its character. The ISO section key and
// keypad keys cannot be named for now; a chord on them is rarely wanted and
// keypad names would double the table.

/// A non modifier key a key chord can use, such as `space` or `k`.
public enum ChordKey: String, CaseIterable, Sendable, Hashable {
  case letterA = "a"
  case letterB = "b"
  case letterC = "c"
  case letterD = "d"
  case letterE = "e"
  case letterF = "f"
  case letterG = "g"
  case letterH = "h"
  case letterI = "i"
  case letterJ = "j"
  case letterK = "k"
  case letterL = "l"
  case letterM = "m"
  case letterN = "n"
  case letterO = "o"
  case letterP = "p"
  case letterQ = "q"
  case letterR = "r"
  case letterS = "s"
  case letterT = "t"
  case letterU = "u"
  case letterV = "v"
  case letterW = "w"
  case letterX = "x"
  case letterY = "y"
  case letterZ = "z"
  case digit0 = "0"
  case digit1 = "1"
  case digit2 = "2"
  case digit3 = "3"
  case digit4 = "4"
  case digit5 = "5"
  case digit6 = "6"
  case digit7 = "7"
  case digit8 = "8"
  case digit9 = "9"
  case function1 = "f1"
  case function2 = "f2"
  case function3 = "f3"
  case function4 = "f4"
  case function5 = "f5"
  case function6 = "f6"
  case function7 = "f7"
  case function8 = "f8"
  case function9 = "f9"
  case function10 = "f10"
  case function11 = "f11"
  case function12 = "f12"
  case function13 = "f13"
  case function14 = "f14"
  case function15 = "f15"
  case function16 = "f16"
  case function17 = "f17"
  case function18 = "f18"
  case function19 = "f19"
  case function20 = "f20"
  case space
  case returnKey = "return"
  case tab
  case escape
  case delete
  case forwardDelete = "forward-delete"
  case home
  case end
  case pageUp = "page-up"
  case pageDown = "page-down"
  case leftArrow = "left-arrow"
  case rightArrow = "right-arrow"
  case upArrow = "up-arrow"
  case downArrow = "down-arrow"
  case minus
  case equals
  case leftBracket = "left-bracket"
  case rightBracket = "right-bracket"
  case backslash
  case semicolon
  case quote
  case comma
  case period
  case slash
  case grave
}

extension ChordKey {
  /// The macOS virtual key code a hot key is registered with: the `kVK_`
  /// constants of the Carbon HIToolbox `Events.h` header, macOS 27.2 SDK. Kept
  /// beside the names so the app target needs no second key table.
  public var macOSVirtualKeyCode: UInt16 {
    switch self {
    case .letterA: 0x00
    case .letterB: 0x0B
    case .letterC: 0x08
    case .letterD: 0x02
    case .letterE: 0x0E
    case .letterF: 0x03
    case .letterG: 0x05
    case .letterH: 0x04
    case .letterI: 0x22
    case .letterJ: 0x26
    case .letterK: 0x28
    case .letterL: 0x25
    case .letterM: 0x2E
    case .letterN: 0x2D
    case .letterO: 0x1F
    case .letterP: 0x23
    case .letterQ: 0x0C
    case .letterR: 0x0F
    case .letterS: 0x01
    case .letterT: 0x11
    case .letterU: 0x20
    case .letterV: 0x09
    case .letterW: 0x0D
    case .letterX: 0x07
    case .letterY: 0x10
    case .letterZ: 0x06
    case .digit0: 0x1D
    case .digit1: 0x12
    case .digit2: 0x13
    case .digit3: 0x14
    case .digit4: 0x15
    case .digit5: 0x17
    case .digit6: 0x16
    case .digit7: 0x1A
    case .digit8: 0x1C
    case .digit9: 0x19
    case .function1: 0x7A
    case .function2: 0x78
    case .function3: 0x63
    case .function4: 0x76
    case .function5: 0x60
    case .function6: 0x61
    case .function7: 0x62
    case .function8: 0x64
    case .function9: 0x65
    case .function10: 0x6D
    case .function11: 0x67
    case .function12: 0x6F
    case .function13: 0x69
    case .function14: 0x6B
    case .function15: 0x71
    case .function16: 0x6A
    case .function17: 0x40
    case .function18: 0x4F
    case .function19: 0x50
    case .function20: 0x5A
    case .space: 0x31
    case .returnKey: 0x24
    case .tab: 0x30
    case .escape: 0x35
    case .delete: 0x33
    case .forwardDelete: 0x75
    case .home: 0x73
    case .end: 0x77
    case .pageUp: 0x74
    case .pageDown: 0x79
    case .leftArrow: 0x7B
    case .rightArrow: 0x7C
    case .upArrow: 0x7E
    case .downArrow: 0x7D
    case .minus: 0x1B
    case .equals: 0x18
    case .leftBracket: 0x21
    case .rightBracket: 0x1E
    case .backslash: 0x2A
    case .semicolon: 0x29
    case .quote: 0x27
    case .comma: 0x2B
    case .period: 0x2F
    case .slash: 0x2C
    case .grave: 0x32
    }
  }

  /// The chord key with this macOS virtual key code, or nil for a key no chord
  /// can name.
  public init?(macOSVirtualKeyCode: UInt16) {
    guard
      let found = ChordKey.allCases.first(where: { candidate in
        candidate.macOSVirtualKeyCode == macOSVirtualKeyCode
      })
    else { return nil }
    self = found
  }

  /// True for a key that types a character: a letter, digit, punctuation mark
  /// or space. With Shift alone such a key still types (a capital, a symbol),
  /// so a hot key on it would take that character from every application.
  public var typesACharacter: Bool {
    switch self {
    case .function1, .function2, .function3, .function4, .function5, .function6, .function7,
      .function8, .function9, .function10, .function11, .function12, .function13, .function14,
      .function15, .function16, .function17, .function18, .function19, .function20, .returnKey,
      .tab, .escape, .delete, .forwardDelete, .home, .end, .pageUp, .pageDown, .leftArrow,
      .rightArrow, .upArrow, .downArrow:
      false
    default:
      true
    }
  }
}
