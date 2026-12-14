// Text a provider or the daemon supplies, made safe to show by the one rule
// the command line and the macOS provider use (section 12):
// shared/rust/tfii-displayable-text, whose crate documentation states it in
// full. Control characters and the disguising characters are removed
// wherever they stand: a right to left override makes `gnp.exe` read as
// `exe.png`, a line separator breaks a one line label, a zero width
// character makes two titles look the same, and tag characters can carry a
// whole hidden text. Joiners stay only between two visible characters that
// are not ASCII, and a variation selector only directly after a character it
// applies to (an emoji, a keycap base, an ideograph, a Mongolian letter or a
// character of a block with standardized variants), so joined emoji and
// Persian or Indic words are shown whole and selectors cannot carry hidden
// bytes after ASCII letters or blanks. Each character is removed, not replaced, as section 12 asks.

public enum ProviderText {
  // The tables are copies of the Rust crate's. A panel cannot link that
  // crate for one function without a C ABI of its own, so
  // `SharedDisplayableTextTests` reads the crate's source and checks each
  // table equal to it, and runs the cases file both sides share.

  /// `DISGUISING_CHARACTERS`: removed wherever they stand.
  public static let disguisingCharacters: [ClosedRange<UInt32>] = [
    0x00AD...0x00AD, 0x034F...0x034F, 0x061C...0x061C, 0x115F...0x1160, 0x17B4...0x17B5,
    0x180E...0x180E, 0x200B...0x200B, 0x200E...0x200F, 0x2028...0x202E, 0x2060...0x206F,
    0x3164...0x3164, 0xFEFF...0xFEFF, 0xFFA0...0xFFA0, 0xFFF0...0xFFFB, 0x1_3430...0x1_343F,
    0x1_6FE4...0x1_6FE4, 0x1_BCA0...0x1_BCA3, 0x1_D173...0x1_D17A, 0xE_0000...0xE_00FF,
    0xE_01F0...0xE_0FFF,
  ]

  /// `JOINERS`: kept only between two visible characters that are not ASCII.
  public static let joiners: [ClosedRange<UInt32>] = [0x200C...0x200C, 0x200D...0x200D]

  /// `VARIATION_SELECTORS`: kept only directly after a character they apply to.
  public static let variationSelectors: [ClosedRange<UInt32>] = [
    0x180B...0x180D, 0x180F...0x180F, 0xFE00...0xFE0F, 0xE_0100...0xE_01EF,
  ]

  /// `EMOJI_VARIATION_BASES`: what U+FE0E and U+FE0F apply to.
  public static let emojiVariationBases: [ClosedRange<UInt32>] = [
    0x00A9...0x00A9, 0x00AE...0x00AE, 0x203C...0x203C, 0x2049...0x2049, 0x2122...0x2122,
    0x2139...0x2139, 0x2194...0x2199, 0x21A9...0x21AA, 0x231A...0x231B, 0x2328...0x2328,
    0x23CF...0x23CF, 0x23E9...0x23F3, 0x23F8...0x23FA, 0x24C2...0x24C2, 0x25AA...0x25AB,
    0x25B6...0x25B6, 0x25C0...0x25C0, 0x25FB...0x25FE, 0x2600...0x2604, 0x260E...0x260E,
    0x2611...0x2611, 0x2614...0x2615, 0x2618...0x2618, 0x261D...0x261D, 0x2620...0x2620,
    0x2622...0x2623, 0x2626...0x2626, 0x262A...0x262A, 0x262E...0x262F, 0x2638...0x263A,
    0x2640...0x2640, 0x2642...0x2642, 0x2648...0x2653, 0x265F...0x2660, 0x2663...0x2663,
    0x2665...0x2666, 0x2668...0x2668, 0x267B...0x267B, 0x267E...0x267F, 0x2692...0x2697,
    0x2699...0x2699, 0x269B...0x269C, 0x26A0...0x26A1, 0x26A7...0x26A7, 0x26AA...0x26AB,
    0x26B0...0x26B1, 0x26BD...0x26BE, 0x26C4...0x26C5, 0x26C8...0x26C8, 0x26CE...0x26CF,
    0x26D1...0x26D1, 0x26D3...0x26D4, 0x26E9...0x26EA, 0x26F0...0x26F5, 0x26F7...0x26FA,
    0x26FD...0x26FD, 0x2702...0x2702, 0x2705...0x2705, 0x2708...0x270D, 0x270F...0x270F,
    0x2712...0x2712, 0x2714...0x2714, 0x2716...0x2716, 0x271D...0x271D, 0x2721...0x2721,
    0x2728...0x2728, 0x2733...0x2734, 0x2744...0x2744, 0x2747...0x2747, 0x274C...0x274C,
    0x274E...0x274E, 0x2753...0x2755, 0x2757...0x2757, 0x2763...0x2764, 0x2795...0x2797,
    0x27A1...0x27A1, 0x27B0...0x27B0, 0x27BF...0x27BF, 0x2934...0x2935, 0x2B05...0x2B07,
    0x2B1B...0x2B1C, 0x2B50...0x2B50, 0x2B55...0x2B55, 0x3030...0x3030, 0x303D...0x303D,
    0x3297...0x3297, 0x3299...0x3299, 0x1_F004...0x1_F004, 0x1_F0CF...0x1_F0CF, 0x1_F170...0x1_F171,
    0x1_F17E...0x1_F17F, 0x1_F18E...0x1_F18E, 0x1_F191...0x1_F19A, 0x1_F201...0x1_F202,
    0x1_F21A...0x1_F21A, 0x1_F22F...0x1_F22F, 0x1_F232...0x1_F23A, 0x1_F250...0x1_F251,
    0x1_F300...0x1_F321, 0x1_F324...0x1_F393, 0x1_F396...0x1_F397, 0x1_F399...0x1_F39B,
    0x1_F39E...0x1_F3F0, 0x1_F3F3...0x1_F3F5, 0x1_F3F7...0x1_F3FA, 0x1_F400...0x1_F4FD,
    0x1_F4FF...0x1_F53D, 0x1_F549...0x1_F54E, 0x1_F550...0x1_F567, 0x1_F56F...0x1_F570,
    0x1_F573...0x1_F57A, 0x1_F587...0x1_F587, 0x1_F58A...0x1_F58D, 0x1_F590...0x1_F590,
    0x1_F595...0x1_F596, 0x1_F5A4...0x1_F5A5, 0x1_F5A8...0x1_F5A8, 0x1_F5B1...0x1_F5B2,
    0x1_F5BC...0x1_F5BC, 0x1_F5C2...0x1_F5C4, 0x1_F5D1...0x1_F5D3, 0x1_F5DC...0x1_F5DE,
    0x1_F5E1...0x1_F5E1, 0x1_F5E3...0x1_F5E3, 0x1_F5E8...0x1_F5E8, 0x1_F5EF...0x1_F5EF,
    0x1_F5F3...0x1_F5F3, 0x1_F5FA...0x1_F64F, 0x1_F680...0x1_F6C5, 0x1_F6CB...0x1_F6D2,
    0x1_F6D5...0x1_F6D8, 0x1_F6DC...0x1_F6E5, 0x1_F6E9...0x1_F6E9, 0x1_F6EB...0x1_F6EC,
    0x1_F6F0...0x1_F6F0, 0x1_F6F3...0x1_F6FC, 0x1_F7E0...0x1_F7EB, 0x1_F7F0...0x1_F7F0,
    0x1_F90C...0x1_F93A, 0x1_F93C...0x1_F945, 0x1_F947...0x1_F9FF, 0x1_FA70...0x1_FA7C,
    0x1_FA80...0x1_FA8A, 0x1_FA8E...0x1_FAC6, 0x1_FAC8...0x1_FAC8, 0x1_FACD...0x1_FADC,
    0x1_FADF...0x1_FAEA, 0x1_FAEF...0x1_FAF8,
  ]

  /// `KEYCAP_BASES`: the ASCII characters U+FE0F applies to, only when U+20E3
  /// follows.
  public static let keycapBases: [ClosedRange<UInt32>] = [
    0x0023...0x0023, 0x002A...0x002A, 0x0030...0x0039,
  ]

  /// `STANDARDIZED_VARIATION_BASES`: what U+FE00 to U+FE0D apply to besides
  /// the ideographs.
  public static let standardizedVariationBases: [ClosedRange<UInt32>] = [
    0x1000...0x102A, 0x103F...0x1055, 0x105A...0x105D, 0x1061...0x1061, 0x1065...0x1066,
    0x106E...0x1070, 0x1075...0x1081, 0x108E...0x108E, 0x1090...0x1099, 0x109E...0x109F,
    0x2200...0x22FF, 0x2A00...0x2AFF, 0xA840...0xA877, 0xA9E0...0xA9E4, 0xA9E6...0xA9FE,
    0xAA60...0xAA7A, 0xAA7E...0xAA7F, 0x1_0AC0...0x1_0AE4, 0x1_0AEB...0x1_0AF6,
  ]

  /// `IDEOGRAPHIC_VARIATION_BASES`: what the ideographic variation selectors
  /// and U+FE00 to U+FE0D apply to.
  public static let ideographicVariationBases: [ClosedRange<UInt32>] = [
    0x3006...0x3007, 0x3021...0x3029, 0x3038...0x303A, 0x3400...0x4DBF, 0x4E00...0x9FFF,
    0xF900...0xFA6D, 0xFA70...0xFAD9, 0x1_6FF2...0x1_6FF6, 0x1_7000...0x1_8CD5, 0x1_8CFF...0x1_8D1E,
    0x1_8D80...0x1_8DF2, 0x1_B170...0x1_B2FB, 0x2_0000...0x2_A6DF, 0x2_A700...0x2_B81D,
    0x2_B820...0x2_CEAD, 0x2_CEB0...0x2_EBE0, 0x2_EBF0...0x2_EE5D, 0x2_F800...0x2_FA1D,
    0x3_0000...0x3_134A, 0x3_1350...0x3_3479,
  ]

  /// `MONGOLIAN_VARIATION_BASES`: what the Mongolian free variation
  /// selectors apply to.
  public static let mongolianVariationBases: [ClosedRange<UInt32>] = [
    0x1820...0x1842, 0x1844...0x1878, 0x1880...0x1884, 0x1887...0x18A8, 0x18AA...0x18AA,
  ]

  /// `BLANK_CHARACTERS`: kept, but draw nothing, so no joiner joins them
  /// (and `shows_anything`, on the Rust side, counts them as blank).
  public static let blankCharacters: [ClosedRange<UInt32>] = [
    0x1_3441...0x1_3442, 0x1_D159...0x1_D159,
  ]

  /// The combining enclosing keycap, which a keycap base's U+FE0F must be
  /// followed by.
  private static let enclosingKeycap: Unicode.Scalar = "\u{20E3}"

  /// `BLACK_FLAG` and `CANCEL_TAG`, which open and close a subdivision flag.
  public static let blackFlag: Unicode.Scalar = "\u{1F3F4}"
  public static let cancelTag: Unicode.Scalar = "\u{E007F}"

  /// `SUBDIVISION_FLAGS`: England, Scotland and Wales, the only subdivision
  /// flags Unicode recommends for general interchange, keep their tags.
  public static let subdivisionFlags = ["gbeng", "gbsct", "gbwls"]

  /// Each recommended flag as its scalars: the black flag, the tag of each
  /// letter (its ASCII value plus U+E0000), and the cancel tag.
  private static let recommendedFlags: [[Unicode.Scalar]] = subdivisionFlags.map { subdivision in
    [blackFlag]
      + subdivision.unicodeScalars.compactMap { letter in Unicode.Scalar(0xE_0000 + letter.value) }
      + [cancelTag]
  }

  private static func isIn(_ ranges: [ClosedRange<UInt32>], _ scalar: Unicode.Scalar) -> Bool {
    ranges.contains { range in range.contains(scalar.value) }
  }

  private static func isAlwaysRemoved(_ scalar: Unicode.Scalar) -> Bool {
    scalar.properties.generalCategory == .control || isIn(disguisingCharacters, scalar)
  }

  private static func isJoiner(_ scalar: Unicode.Scalar) -> Bool {
    isIn(joiners, scalar)
  }

  private static func isVariationSelector(_ scalar: Unicode.Scalar) -> Bool {
    isIn(variationSelectors, scalar)
  }

  /// A character a joiner may join, if not ASCII.
  private static func isVisibleBase(_ scalar: Unicode.Scalar) -> Bool {
    !scalar.properties.isWhitespace && !isJoiner(scalar) && !isVariationSelector(scalar)
  }

  /// Whether `selector` applies to `base`, as the Rust crate's
  /// `selector_applies` decides. No base table holds white space, a joiner or
  /// a selector, so at most one selector follows each base.
  private static func selectorApplies(
    _ selector: Unicode.Scalar, to base: Unicode.Scalar, before after: Unicode.Scalar?
  ) -> Bool {
    switch selector.value {
    case 0xFE0E: return isIn(emojiVariationBases, base)
    case 0xFE0F:
      return isIn(emojiVariationBases, base)
        || (isIn(keycapBases, base) && after == enclosingKeycap)
    case 0xFE00...0xFE0D:
      return isIn(standardizedVariationBases, base) || isIn(ideographicVariationBases, base)
    case 0xE_0100...0xE_01EF: return isIn(ideographicVariationBases, base)
    case 0x180B...0x180D, 0x180F: return isIn(mongolianVariationBases, base)
    default: return false
    }
  }

  /// A character a joiner may join.
  private static func isJoinable(_ scalar: Unicode.Scalar) -> Bool {
    isVisibleBase(scalar) && !scalar.isASCII && !isIn(blankCharacters, scalar)
  }

  /// The scalars without those always removed, keeping each recommended
  /// subdivision flag whole.
  private static func withoutAlwaysRemoved(_ scalars: [Unicode.Scalar]) -> [Unicode.Scalar] {
    var kept: [Unicode.Scalar] = []
    kept.reserveCapacity(scalars.count)
    var index = 0
    while index < scalars.count {
      let scalar = scalars[index]
      if scalar == blackFlag,
        let flag = recommendedFlags.first(where: { flag in scalars[index...].starts(with: flag) })
      {
        kept.append(contentsOf: flag)
        index += flag.count
        continue
      }
      if !isAlwaysRemoved(scalar) {
        kept.append(scalar)
      }
      index += 1
    }
    return kept
  }

  public static func displayable(_ text: String) -> String {
    // Joiners and selectors are judged by their neighbours once the always
    // removed are gone, as the Rust crate judges them.
    let kept = withoutAlwaysRemoved(Array(text.unicodeScalars))
    var shown = String.UnicodeScalarView()
    for (index, scalar) in kept.enumerated() {
      if isJoiner(scalar) {
        // The character before is the last one shown, past any selector on it.
        let before = shown.last { earlier in !isVariationSelector(earlier) }
        let after = index + 1 < kept.count ? kept[index + 1] : nil
        guard let before, let after, isJoinable(before), isJoinable(after) else {
          continue
        }
      } else if isVariationSelector(scalar) {
        let after = index + 1 < kept.count ? kept[index + 1] : nil
        guard let before = shown.last, selectorApplies(scalar, to: before, before: after) else {
          continue
        }
      }
      shown.append(scalar)
    }
    return String(shown)
  }
}
