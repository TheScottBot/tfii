/// The rule for text a person reads in a menu: a theme's name, its font
/// family and its notes. It is the schema's `$defs/visible_text` pattern
/// written as scalar ranges; `ThemeFormatTests` checks the two agree on every
/// scalar where either could differ (datum 0.7).
enum ThemeText {
  /// Scalars no visible text may hold: every control (Cc), format character
  /// (Cf), and line or paragraph separator (Zl, Zp) by Unicode 17's tables,
  /// and the invisible characters of other categories: the combining
  /// grapheme joiner, the Hangul and half width fillers, the Khitan small
  /// script filler, the Khmer inherent vowels, the Mongolian free variation
  /// selectors, the Braille blank, the
  /// variation selectors, the whole tags and variation selectors supplement
  /// block, the Egyptian format controls block, the shorthand format
  /// controls and the musical formatting controls, and the specials. Each
  /// can make a name read differently from what it holds.
  static let forbiddenScalars: [ClosedRange<UInt32>] = [
    0x0000...0x001F, 0x007F...0x009F, 0x00AD...0x00AD, 0x034F...0x034F, 0x0600...0x0605,
    0x061C...0x061C, 0x06DD...0x06DD, 0x070F...0x070F, 0x0890...0x0891, 0x08E2...0x08E2,
    0x115F...0x1160, 0x17B4...0x17B5, 0x180B...0x180F, 0x200B...0x200F, 0x2028...0x202E,
    0x2060...0x206F, 0x2800...0x2800, 0x3164...0x3164, 0xFE00...0xFE0F, 0xFEFF...0xFEFF,
    0xFFA0...0xFFA0, 0xFFF0...0xFFFB, 0x1_10BD...0x1_10BD, 0x1_10CD...0x1_10CD,
    0x1_3430...0x1_345F, 0x1_6FE4...0x1_6FE4, 0x1_BCA0...0x1_BCA3, 0x1_D173...0x1_D17A,
    0xE_0000...0xE_0FFF,
  ]

  /// Spaces, which visible text may hold but not consist of.
  static let spaceScalars: [ClosedRange<UInt32>] = [
    0x0020...0x0020, 0x00A0...0x00A0, 0x1680...0x1680, 0x2000...0x200A, 0x202F...0x202F,
    0x205F...0x205F, 0x3000...0x3000,
  ]

  /// Counted in Unicode scalars, as JSON Schema's `maxLength` counts.
  static func isVisible(_ text: String, maximumCharacters: Int) -> Bool {
    let scalarValues = text.unicodeScalars.map(\.value)
    guard (1...maximumCharacters).contains(scalarValues.count) else {
      return false
    }
    let holdsForbidden = scalarValues.contains { value in contains(forbiddenScalars, value) }
    let holdsVisible = scalarValues.contains { value in !contains(spaceScalars, value) }
    return !holdsForbidden && holdsVisible
  }

  static func isSpace(_ value: UInt32) -> Bool {
    contains(spaceScalars, value)
  }

  private static func contains(_ ranges: [ClosedRange<UInt32>], _ value: UInt32) -> Bool {
    ranges.contains { range in range.contains(value) }
  }
}
