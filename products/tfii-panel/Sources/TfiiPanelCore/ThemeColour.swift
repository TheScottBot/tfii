/// An opaque sRGB colour from a theme file. The format has no alpha, so every
/// contrast ratio is exact and every outline is solid (shared/theme/README.md).
public struct ThemeColour: Equatable, Hashable, Sendable {
  public let red: UInt8
  public let green: UInt8
  public let blue: UInt8

  public init(red: UInt8, green: UInt8, blue: UInt8) {
    self.red = red
    self.green = green
    self.blue = blue
  }

  /// Reads `#rrggbb` in either case, and nothing else.
  public init?(hexadecimal text: String) {
    let characters = Array(text.utf8)
    guard characters.count == 7, characters[0] == UInt8(ascii: "#") else {
      return nil
    }
    var channels: [UInt8] = []
    for channelIndex in 0..<3 {
      let start = 1 + channelIndex * 2
      guard
        let high = Self.hexadecimalDigitValue(characters[start]),
        let low = Self.hexadecimalDigitValue(characters[start + 1])
      else {
        return nil
      }
      channels.append(high * 16 + low)
    }
    self.init(red: channels[0], green: channels[1], blue: channels[2])
  }

  private static func hexadecimalDigitValue(_ character: UInt8) -> UInt8? {
    switch character {
    case UInt8(ascii: "0")...UInt8(ascii: "9"):
      return character - UInt8(ascii: "0")
    case UInt8(ascii: "a")...UInt8(ascii: "f"):
      return character - UInt8(ascii: "a") + 10
    case UInt8(ascii: "A")...UInt8(ascii: "F"):
      return character - UInt8(ascii: "A") + 10
    default:
      return nil
    }
  }
}
