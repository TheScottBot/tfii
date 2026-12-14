import Foundation
import XCTest

@testable import TfiiPanelCore
@testable import TfiiPanelModel

/// Provider text is shown by the one rule the command line and the macOS
/// provider use, `shared/rust/tfii-displayable-text` (F1). Its tables are
/// read from that crate's source and its cases from the file both sides run,
/// so the Swift copy cannot drift from the Rust one.
final class SharedDisplayableTextTests: XCTestCase {
  private static var repositoryRoot: URL {
    var directory = URL(fileURLWithPath: #filePath)
    for _ in 0..<5 {
      directory.deleteLastPathComponent()
    }
    return directory
  }

  private static let crateDirectory = repositoryRoot.appendingPathComponent(
    "shared/rust/tfii-displayable-text")

  private static func rustSource() throws -> String {
    try String(
      contentsOf: crateDirectory.appendingPathComponent("src/lib.rs"), encoding: .utf8)
  }

  /// The text between `opening` and the next `closing` in `source`.
  private static func declaration(
    _ opening: String, closing: String, in source: String
  ) throws -> String {
    let start = try XCTUnwrap(source.range(of: opening), opening)
    let end = try XCTUnwrap(
      source.range(of: closing, range: start.upperBound..<source.endIndex), opening)
    return String(source[start.upperBound..<end.lowerBound])
  }

  private static func captures(of pattern: String, in text: String) throws -> [[String]] {
    try NSRegularExpression(pattern: pattern, options: [.caseInsensitive])
      .matches(in: text, range: NSRange(text.startIndex..., in: text))
      .map { match in
        (1..<match.numberOfRanges).compactMap { group in
          Range(match.range(at: group), in: text).map { range in String(text[range]) }
        }
      }
  }

  /// A Rust table of `char` ranges, read from the crate's source. Every
  /// range in it must be read, so a range written another way fails rather
  /// than being skipped.
  private static func rustTable(named name: String) throws -> [ClosedRange<UInt32>] {
    let table = try declaration(
      "pub const \(name): &[RangeInclusive<char>] = &[", closing: "];", in: rustSource())
    let ranges = try captures(
      of: "'\\\\u\\{([0-9a-f]+)\\}'\\.\\.='\\\\u\\{([0-9a-f]+)\\}'", in: table
    ).map { pair -> ClosedRange<UInt32> in
      let first = try XCTUnwrap(UInt32(pair[0], radix: 16))
      let last = try XCTUnwrap(UInt32(pair[1], radix: 16))
      return first...last
    }
    XCTAssertFalse(ranges.isEmpty, name)
    XCTAssertEqual(table.components(separatedBy: "..=").count - 1, ranges.count, name)
    return ranges
  }

  private static func rustCharacter(named name: String) throws -> UInt32 {
    let value = try declaration(
      "pub const \(name): char = '\\u{", closing: "}'", in: rustSource())
    return try XCTUnwrap(UInt32(value, radix: 16), name)
  }

  func testEveryTableIsExactlyTheSharedCratesTable() throws {
    XCTAssertEqual(
      ProviderText.disguisingCharacters, try Self.rustTable(named: "DISGUISING_CHARACTERS"))
    XCTAssertEqual(ProviderText.joiners, try Self.rustTable(named: "JOINERS"))
    XCTAssertEqual(
      ProviderText.variationSelectors, try Self.rustTable(named: "VARIATION_SELECTORS"))
    XCTAssertEqual(
      ProviderText.emojiVariationBases, try Self.rustTable(named: "EMOJI_VARIATION_BASES"))
    XCTAssertEqual(ProviderText.keycapBases, try Self.rustTable(named: "KEYCAP_BASES"))
    XCTAssertEqual(
      ProviderText.standardizedVariationBases,
      try Self.rustTable(named: "STANDARDIZED_VARIATION_BASES"))
    XCTAssertEqual(
      ProviderText.ideographicVariationBases,
      try Self.rustTable(named: "IDEOGRAPHIC_VARIATION_BASES"))
    XCTAssertEqual(
      ProviderText.mongolianVariationBases, try Self.rustTable(named: "MONGOLIAN_VARIATION_BASES"))
    XCTAssertEqual(ProviderText.blankCharacters, try Self.rustTable(named: "BLANK_CHARACTERS"))
    XCTAssertEqual(ProviderText.blackFlag.value, try Self.rustCharacter(named: "BLACK_FLAG"))
    XCTAssertEqual(ProviderText.cancelTag.value, try Self.rustCharacter(named: "CANCEL_TAG"))
    let flags = try Self.declaration(
      "pub const SUBDIVISION_FLAGS: &[&str] = &[", closing: "];", in: Self.rustSource())
    XCTAssertEqual(
      ProviderText.subdivisionFlags,
      try Self.captures(of: "\"([a-z]+)\"", in: flags).map { groups in groups[0] })
  }

  private struct DisplayableCase: Decodable {
    let why: String
    let text: String
    let displayable: String
    let showsAnything: Bool

    enum CodingKeys: String, CodingKey {
      case why, text, displayable
      case showsAnything = "shows_anything"
    }
  }

  private static func scalarValues(_ text: String) -> [String] {
    text.unicodeScalars.map { scalar in "U+" + String(scalar.value, radix: 16, uppercase: true) }
  }

  func testEverySharedCaseIsShownAsItStates() throws {
    let cases = try JSONDecoder().decode(
      [DisplayableCase].self,
      from: Data(
        contentsOf: Self.crateDirectory.appendingPathComponent(
          "testdata/displayable-cases.json")))
    XCTAssertGreaterThanOrEqual(cases.count, 40)
    for sharedCase in cases {
      XCTAssertEqual(
        Self.scalarValues(ProviderText.displayable(sharedCase.text)),
        Self.scalarValues(sharedCase.displayable), sharedCase.why)
    }
  }

  func testAFamilyJoinedByZwjIsKeptWholeAndCountsAsOneCharacter() {
    let family = "\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}\u{200D}\u{1F466}"
    let shown = ProviderText.displayable("Photos of the \(family)")
    XCTAssertEqual(shown, "Photos of the \(family)")
    XCTAssertEqual(shown.count, 15)
  }

  func testHiddenTextInTagCharactersIsRemoved() {
    let hidden = String(
      String.UnicodeScalarView(
        "focus the bank".unicodeScalars.compactMap { letter in
          Unicode.Scalar(0xE_0000 + letter.value)
        }))
    XCTAssertEqual(ProviderText.displayable("Plan\(hidden)\u{E007F}"), "Plan")
    XCTAssertEqual(ProviderText.displayable("\u{1F3F4}\(hidden)\u{E007F}"), "\u{1F3F4}")
  }

  func testTheThreeRecommendedSubdivisionFlagsAreKeptWholeAndOthersShowTheBlackFlag() {
    let england = "\u{1F3F4}\u{E0067}\u{E0062}\u{E0065}\u{E006E}\u{E0067}\u{E007F}"
    XCTAssertEqual(ProviderText.displayable(england), england)
    XCTAssertEqual(england.count, 1)
    let texas = "\u{1F3F4}\u{E0075}\u{E0073}\u{E0074}\u{E0078}\u{E007F}"
    XCTAssertEqual(ProviderText.displayable(texas), "\u{1F3F4}")
  }

  /// Every format character Swift's Unicode tables know is removed by the
  /// rule, kept only where it joins or modifies, or one of the visible
  /// prefixed number and abbreviation marks the rule keeps on purpose. A
  /// newer Unicode adding an invisible format character fails here.
  func testEveryFormatCharacterIsCoveredOrAKnownVisibleMark() {
    let visibleMarks: [ClosedRange<UInt32>] = [
      0x0600...0x0605, 0x06DD...0x06DD, 0x070F...0x070F, 0x0890...0x0891, 0x08E2...0x08E2,
      0x1_10BD...0x1_10BD, 0x1_10CD...0x1_10CD,
    ]
    let covered =
      ProviderText.disguisingCharacters + ProviderText.joiners + ProviderText.variationSelectors
      + visibleMarks
    var uncovered: [String] = []
    for value in UInt32(0)...0x10_FFFF {
      guard let scalar = Unicode.Scalar(value), scalar.properties.generalCategory == .format
      else { continue }
      if !covered.contains(where: { range in range.contains(value) }) {
        uncovered.append("U+" + String(value, radix: 16, uppercase: true))
      }
    }
    XCTAssertEqual(uncovered, [])
  }

  /// A theme's visible text is refused, not stripped, and stays its own
  /// list (ThemeText): it is a rule of the theme format, mirrored in the
  /// schema's pattern, and refuses every format character, joiners and
  /// selectors included. It must still refuse everything provider text may
  /// lose, so a theme name can never hold what a title cannot show.
  func testThemeVisibleTextRefusesEveryCharacterProviderTextMayRemove() {
    let provider =
      ProviderText.disguisingCharacters + ProviderText.joiners + ProviderText.variationSelectors
    var accepted: [String] = []
    for range in provider {
      for value in range {
        let refused = ThemeText.forbiddenScalars.contains { forbidden in forbidden.contains(value) }
        if !refused {
          accepted.append("U+" + String(value, radix: 16, uppercase: true))
        }
      }
    }
    XCTAssertEqual(accepted, [])
  }

  /// The generated base tables are what Swift's Unicode properties give, so
  /// they can be generated again and checked on any toolchain. A scalar this
  /// Swift does not know yet (no age) may be in a table or not, so an older
  /// toolchain does not fail on emoji or ideographs added since.
  func testTheGeneratedBaseTablesMatchSwiftsUnicodeProperties() {
    let standardizedBlocks: [ClosedRange<UInt32>] = [
      0x1000...0x109F, 0x2200...0x22FF, 0x2A00...0x2AFF, 0xA840...0xA877, 0xA9E0...0xA9FF,
      0xAA60...0xAA7F, 0x1_0AC0...0x1_0AFF,
    ]
    let notVisible: Set<Unicode.GeneralCategory> = [
      .nonspacingMark, .spacingMark, .enclosingMark, .format, .spaceSeparator,
      .lineSeparator, .paragraphSeparator, .privateUse, .unassigned, .control, .surrogate,
    ]
    let generated: [(String, [ClosedRange<UInt32>], (Unicode.Scalar) -> Bool)] = [
      (
        "standardized", ProviderText.standardizedVariationBases,
        { scalar in
          standardizedBlocks.contains { block in block.contains(scalar.value) }
            && !notVisible.contains(scalar.properties.generalCategory)
        }
      ),
      (
        "emoji", ProviderText.emojiVariationBases,
        { scalar in
          scalar.properties.isEmoji && !scalar.isASCII && !scalar.properties.isEmojiModifier
            && !(0x1F1E6...0x1F1FF).contains(scalar.value)
        }
      ),
      (
        "ideographic", ProviderText.ideographicVariationBases,
        { scalar in
          scalar.properties.isIdeographic
            && !ProviderText.disguisingCharacters.contains { range in range.contains(scalar.value) }
        }
      ),
      (
        "Mongolian", ProviderText.mongolianVariationBases,
        { scalar in
          (0x1800...0x18AF).contains(scalar.value)
            && scalar.properties.generalCategory == .otherLetter
        }
      ),
    ]
    for (name, table, expected) in generated {
      var differing: [String] = []
      for value in UInt32(0)...0x10_FFFF {
        guard let scalar = Unicode.Scalar(value), scalar.properties.age != nil else { continue }
        let held = table.contains { range in range.contains(value) }
        if held != expected(scalar) {
          differing.append("U+" + String(value, radix: 16, uppercase: true))
        }
      }
      XCTAssertEqual(differing, [], name)
    }
  }

  /// No base a selector applies to draws nothing or is anything but a
  /// visible character: not blank, removed, a mark, a format character, a
  /// space or separator, private use or unassigned. So no selector can ride
  /// behind nothing. Scalars this Swift does not know yet are skipped.
  func testEveryBaseIsAVisibleCharacter() {
    let refusedCategories: Set<Unicode.GeneralCategory> = [
      .nonspacingMark, .spacingMark, .enclosingMark, .format, .spaceSeparator,
      .lineSeparator, .paragraphSeparator, .privateUse, .unassigned, .control, .surrogate,
    ]
    let bases =
      ProviderText.emojiVariationBases + ProviderText.keycapBases
      + ProviderText.standardizedVariationBases + ProviderText.ideographicVariationBases
      + ProviderText.mongolianVariationBases
    var refused: [String] = []
    for range in bases {
      for value in range {
        guard let scalar = Unicode.Scalar(value), scalar.properties.age != nil else { continue }
        let removed = (ProviderText.disguisingCharacters + ProviderText.blankCharacters)
          .contains { removedRange in removedRange.contains(value) }
        if removed || refusedCategories.contains(scalar.properties.generalCategory)
          || scalar.properties.isWhitespace
        {
          refused.append("U+" + String(value, radix: 16, uppercase: true))
        }
      }
    }
    XCTAssertEqual(refused, [])
  }

  /// A joiner beside a character that draws nothing joins nothing.
  func testNoJoinerJoinsACharacterThatDrawsNothing() {
    for range in ProviderText.blankCharacters {
      for value in range {
        guard let blank = Unicode.Scalar(value) else { continue }
        let shown = ProviderText.displayable("\u{845B}\u{200D}\(blank)\u{200D}\u{845B}")
        XCTAssertFalse(shown.unicodeScalars.contains("\u{200D}"), String(value, radix: 16))
      }
    }
  }
}
