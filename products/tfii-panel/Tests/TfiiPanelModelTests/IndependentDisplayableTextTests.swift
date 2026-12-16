// Independent probes (test-F1) of the panel's copy of the shared rule for
// provider text. The sets here are written from Unicode 17 rather than read
// from ProviderText or the Rust crate, and the Rust crate's own
// independent_displayable_text tests hold the same expectations, so the two
// languages are each pinned to one independent statement of the rule and
// cannot drift together.

import Foundation
import TfiiPanelModel
import XCTest

final class IndependentDisplayableTextTests: XCTestCase {
  /// Unicode 17's Default_Ignorable_Code_Point apart from the joiners and
  /// selectors, plus the separators, the interlinear annotation characters,
  /// the Egyptian hieroglyph format controls and (round 3) the Khitan small
  /// script filler.
  private static let alwaysRemovedFormatCharacters: [ClosedRange<UInt32>] =
    [
      // The fillers that draw nothing: Hangul choseong and jungseong, Hangul,
      // half width Hangul, and the Khitan small script filler.
      0x115F...0x1160, 0x3164...0x3164, 0xFFA0...0xFFA0, 0x1_6FE4...0x1_6FE4,
      // Bidirectional marks, embeddings, overrides and isolates.
      0x061C...0x061C, 0x200E...0x200F, 0x202A...0x202E, 0x2066...0x2069,
      // Zero width, invisible operators, deprecated format characters.
      0x200B...0x200B, 0x2060...0x2065, 0x206A...0x206F, 0xFEFF...0xFEFF,
      // The rest in code point order.
      0x00AD...0x00AD, 0x034F...0x034F, 0x17B4...0x17B5, 0x180E...0x180E, 0x2028...0x2029,
      0xFFF0...0xFFF8, 0xFFF9...0xFFFB, 0x1_3430...0x1_343F, 0x1_BCA0...0x1_BCA3,
      0x1_D173...0x1_D17A, 0xE_0000...0xE_00FF, 0xE_01F0...0xE_0FFF,
    ]

  /// Unicode 17's Variation_Selector property.
  private static let selectors: [ClosedRange<UInt32>] = [
    0x180B...0x180D, 0x180F...0x180F, 0xFE00...0xFE0F, 0xE_0100...0xE_01EF,
  ]

  /// Unicode 17's White_Space property, written out.
  private static let whiteSpace: [ClosedRange<UInt32>] = [
    0x0009...0x000D, 0x0020...0x0020, 0x0085...0x0085, 0x00A0...0x00A0, 0x1680...0x1680,
    0x2000...0x200A, 0x2028...0x2029, 0x202F...0x202F, 0x205F...0x205F, 0x3000...0x3000,
  ]

  private static func within(_ ranges: [ClosedRange<UInt32>], _ value: UInt32) -> Bool {
    ranges.contains { range in range.contains(value) }
  }

  private static func isControl(_ value: UInt32) -> Bool {
    value < 0x20 || (0x7F...0x9F).contains(value)
  }

  private static func scalars(_ text: String) -> [String] {
    text.unicodeScalars.map { scalar in "U+" + String(scalar.value, radix: 16, uppercase: true) }
  }

  /// Every scalar of Unicode between two accented letters, and between two
  /// joiners between them: removed exactly when the independent list says
  /// so, and a joiner beside it kept exactly when it is neither white space,
  /// by Unicode's property, nor ASCII. Rust's `char::is_whitespace` reads
  /// the same property, which the crate's independent tests pin the same way.
  func testEveryScalarIsRemovedOrJoinedExactlyAsTheIndependentListsSay() {
    var wrong: [String] = []
    for value in UInt32(0)...0x10_FFFF {
      guard let scalar = Unicode.Scalar(value) else { continue }
      if value == 0x200C || value == 0x200D || Self.within(Self.selectors, value) {
        continue
      }
      let alwaysRemoved =
        Self.isControl(value) || Self.within(Self.alwaysRemovedFormatCharacters, value)
      let between = ProviderText.displayable("\u{E9}\(scalar)\u{FC}")
      let removed = between == "\u{E9}\u{FC}" && between.unicodeScalars.count == 2
      if removed != alwaysRemoved {
        wrong.append("removed U+" + String(value, radix: 16, uppercase: true))
      }
      if alwaysRemoved { continue }
      let joined = ProviderText.displayable("\u{E9}\u{200D}\(scalar)\u{200D}\u{FC}")
        .unicodeScalars.contains("\u{200D}")
      // Re-aimed in round 3: nor beside a character that draws nothing.
      let drawsNothing = (0x1_3441...0x1_3442).contains(value) || value == 0x1_D159
      let expectedJoined =
        !Self.within(Self.whiteSpace, value) && !scalar.isASCII && !drawsNothing
      if joined != expectedJoined {
        wrong.append("joined U+" + String(value, radix: 16, uppercase: true))
      }
    }
    XCTAssertEqual(wrong, [])
  }

  /// The same combinations the crate's independent tests hold, so the two
  /// copies agree on them by the same independent expectation.
  /// Re-aimed by test-F1 in round 2 (14 December 2026): a selector stays
  /// only after a base it applies to, so the selector cases use the red
  /// heart, an emoji, rather than an accented letter.
  func testJoinersAndSelectorsInEveryCombinationKeepOneOfEachWhereItModifies() {
    let cases: [(String, String)] = [
      ("\u{2764}\u{FE0F}\u{200D}\u{FE0F}\u{1F525}", "\u{2764}\u{FE0F}\u{1F525}"),
      ("\u{2764}\u{200D}\u{FE0F}\u{200D}\u{1F525}", "\u{2764}\u{FE0F}\u{200D}\u{1F525}"),
      ("\u{2764}\u{200D}\u{FE0F}", "\u{2764}\u{FE0F}"),
      ("\u{200D}\u{FE0F}\u{E9}", "\u{E9}"),
      ("\u{E9}\u{200C}\u{200D}\u{200C}\u{FC}", "\u{E9}\u{200C}\u{FC}"),
      ("\u{E9}\u{A0}\u{200D}\u{FC}", "\u{E9}\u{A0}\u{FC}"),
      ("\u{E9}\u{200D}\u{3000}\u{FC}", "\u{E9}\u{3000}\u{FC}"),
      ("\u{E9}\u{1680}\u{200D}\u{FC}", "\u{E9}\u{1680}\u{FC}"),
      ("\u{E9}\u{85}\u{200D}\u{FC}", "\u{E9}\u{200D}\u{FC}"),
      ("\u{E9}\u{200D}\u{202E}\u{200D}\u{200B}\u{200D}\u{FC}", "\u{E9}\u{200D}\u{FC}"),
      ("\u{2764}\u{200B}\u{FE0F}", "\u{2764}\u{FE0F}"),
      ("\u{2764}\u{1B}\u{FE0E}\u{FE0F}", "\u{2764}\u{FE0E}"),
      ("a\u{200B}\u{FE0F}", "a"),
      ("\u{E9}\u{FE0F}\u{200D}\u{FC}", "\u{E9}\u{200D}\u{FC}"),
    ]
    for (text, shown) in cases {
      XCTAssertEqual(
        Self.scalars(ProviderText.displayable(text)), Self.scalars(shown),
        Self.scalars(text).joined(separator: " "))
    }
  }

  /// Every (base, selector) pair Unicode registers, by the tester's own
  /// parse of the crate's vendored `emoji-variation-sequences.txt`,
  /// `StandardizedVariants.txt` and `IVD_Sequences.txt`: the first field of
  /// each data line, two hexadecimal code points.
  private static func registeredPairs() throws -> Set<[UInt32]> {
    var dataDirectory = URL(fileURLWithPath: #filePath)
    for _ in 0..<5 {
      dataDirectory.deleteLastPathComponent()
    }
    dataDirectory.appendPathComponent("shared/rust/tfii-displayable-text/data")
    var pairs = Set<[UInt32]>()
    for name in ["emoji-variation-sequences.txt", "StandardizedVariants.txt", "IVD_Sequences.txt"] {
      let text = try String(contentsOf: dataDirectory.appendingPathComponent(name), encoding: .utf8)
      for line in text.split(separator: "\n") {
        let content = line.split(separator: "#", omittingEmptySubsequences: false)[0]
        guard let sequence = content.split(separator: ";").first,
          !sequence.allSatisfy(\.isWhitespace)
        else { continue }
        let codePoints = sequence.split(separator: " ").compactMap { UInt32($0, radix: 16) }
        XCTAssertEqual(codePoints.count, 2, "\(name): \(line)")
        pairs.insert(codePoints)
      }
    }
    return pairs
  }

  /// Re-aimed by test-T29 (16 December 2026), as the crate's independent
  /// `a_selector_stays_only_after_a_base_it_applies_to` is: a selector stays
  /// only in a pair Unicode registers, one at most, and on ASCII only U+FE0F
  /// on a keycap base before U+20E3. Each hand-picked pair is checked against
  /// the tester's own parse of the vendored files, then every registered
  /// pair, and after each registered base one unregistered selector of each
  /// kind, through the panel's path.
  func testASelectorStaysOnlyAfterABaseItAppliesTo() throws {
    let registered = try Self.registeredPairs()
    XCTAssertGreaterThan(registered.count, 30_000)
    // (text, whether Unicode registers the pair, whether it stays).
    let cases: [(String, Bool, Bool)] = [
      ("\u{2764}\u{FE0F}", true, true), ("\u{2615}\u{FE0E}", true, true),
      ("\u{A9}\u{FE0F}", true, true), ("\u{1F170}\u{FE0E}", true, true),
      ("\u{1F600}\u{FE0F}", false, false), ("\u{1F3F4}\u{FE0F}", false, false),
      ("\u{1F44D}\u{1F3FD}\u{FE0F}", false, false), ("\u{1F1E6}\u{FE0F}", false, false),
      ("1\u{FE0F}\u{20E3}", true, true), ("#\u{FE0F}\u{20E3}", true, true),
      ("*\u{FE0F}\u{20E3}", true, true), ("1\u{FE0F}", true, false),
      ("1\u{FE0E}\u{20E3}", true, false), ("1\u{FE0E}", true, false), ("0\u{FE00}", true, false),
      ("\u{2764}\u{FE00}", false, false), ("\u{2764}\u{E0100}", false, false),
      ("\u{845B}\u{E0100}", true, true), ("\u{845B}\u{E0109}", true, true),
      ("\u{845B}\u{E010A}", false, false), ("\u{20000}\u{E0102}", true, true),
      ("\u{20000}\u{E0103}", false, false), ("\u{3402}\u{E0100}", true, true),
      ("\u{3401}\u{E0100}", false, false), ("\u{3403}\u{E0100}", false, false),
      ("\u{4E00}\u{E01EF}", false, false), ("\u{8279}\u{FE00}", true, true),
      ("\u{349E}\u{FE00}", true, true), ("\u{845B}\u{FE00}", false, false),
      ("\u{845B}\u{FE0F}", false, false), ("\u{845B}\u{180B}", false, false),
      ("\u{2229}\u{FE00}", true, true), ("\u{2229}\u{FE01}", false, false),
      ("\u{1000}\u{FE00}", true, true), ("\u{2229}\u{E0100}", false, false),
      ("\u{1820}\u{180B}", true, true), ("\u{1820}\u{180C}", true, true),
      ("\u{1820}\u{180F}", false, false), ("\u{1820}\u{FE00}", false, false),
      ("\u{180A}\u{180B}", false, false), ("a\u{FE00}", false, false),
      ("a\u{E0100}", false, false), ("\u{A0}\u{FE0F}", false, false),
      ("\u{2800}\u{E0100}", false, false), ("\u{AC00}\u{FE00}", false, false),
      // One selector at most: the first stays, a second registered one goes.
      ("\u{845B}\u{E0100}\u{E0101}", true, true), ("\u{2764}\u{FE0F}\u{FE0E}", true, true),
    ]
    for (text, isRegistered, stays) in cases {
      let values = text.unicodeScalars.map(\.value)
      let selectorAt = try XCTUnwrap(values.firstIndex { Self.within(Self.selectors, $0) })
      XCTAssertEqual(
        registered.contains([values[selectorAt - 1], values[selectorAt]]), isRegistered,
        "the files and the hand-picked list disagree on \(Self.scalars(text))")
      let expected = values.enumerated().filter { index, value in
        (stays && index <= selectorAt) || !Self.within(Self.selectors, value)
      }.map(\.element)
      XCTAssertEqual(
        ProviderText.displayable(text).unicodeScalars.map(\.value), expected,
        Self.scalars(text).joined(separator: " "))
    }

    // Over the whole of the files, bases that are not ASCII.
    let kinds: [ClosedRange<UInt32>] = [
      0x180B...0x180F, 0xFE00...0xFE0D, 0xFE0E...0xFE0F, 0xE_0100...0xE_01EF,
    ]
    var byBase: [UInt32: Set<UInt32>] = [:]
    for pair in registered where pair[0] >= 0x80 {
      byBase[pair[0], default: []].insert(pair[1])
    }
    var mismatched: [String] = []
    for (base, selectors) in byBase {
      var probes = Array(selectors)
      for kind in kinds {
        if let unregistered = kind.first(where: { value in
          value != 0x180E && !selectors.contains(value)
        }) {
          probes.append(unregistered)
        }
      }
      for selector in probes {
        guard let baseScalar = Unicode.Scalar(base), let selectorScalar = Unicode.Scalar(selector)
        else { continue }
        let text = String(String.UnicodeScalarView([baseScalar, selectorScalar]))
        let stays = ProviderText.displayable(text).unicodeScalars.contains(selectorScalar)
        if stays != selectors.contains(selector) {
          mismatched.append(Self.scalars(text).joined(separator: " "))
        }
      }
    }
    XCTAssertGreaterThan(byBase.count, 15_000)
    XCTAssertEqual(Array(mismatched.sorted().prefix(20)), [])
  }

  /// The Khitan small script filler draws nothing yet is Ideographic, so an
  /// ideographic selector after it hides a byte behind nothing (see the
  /// crate's `hidden_bytes_do_not_ride_selectors_on_a_character_that_draws_nothing`).
  func testHiddenBytesDoNotRideSelectorsOnACharacterThatDrawsNothing() throws {
    var text = String.UnicodeScalarView("Plan".unicodeScalars)
    let hidden = Array("focus the terminal".utf8)
    for byte in hidden {
      text.append("\u{16FE4}")
      text.append(try XCTUnwrap(Unicode.Scalar(0xE_0100 + UInt32(byte))))
    }
    let recovered = ProviderText.displayable(String(text)).unicodeScalars.compactMap {
      scalar -> UInt8? in
      (0xE_0100...0xE_01FF).contains(scalar.value) ? UInt8(scalar.value - 0xE_0100) : nil
    }
    XCTAssertNotEqual(recovered, hidden)
  }

  private static let england = "\u{1F3F4}\u{E0067}\u{E0062}\u{E0065}\u{E006E}\u{E0067}\u{E007F}"
  private static let scotland = "\u{1F3F4}\u{E0067}\u{E0062}\u{E0073}\u{E0063}\u{E0074}\u{E007F}"

  func testAFlagWithAnyExtraOrInterruptedTagShowsOnlyTheBlackFlag() {
    let englandTags = String(Self.england.unicodeScalars.dropFirst())
    let cases: [(String, String)] = [
      (Self.england + Self.scotland, Self.england + Self.scotland),
      ("\u{1F3F4}" + Self.england, "\u{1F3F4}" + Self.england),
      (Self.england + "\u{E007F}", Self.england),
      (Self.england + String(Self.scotland.unicodeScalars.dropFirst()), Self.england),
      // Re-aimed by test-T29 (16 December 2026): no variation sequence is
      // registered on the black flag, so its selector goes too.
      ("\u{1F3F4}\u{FE0F}" + englandTags, "\u{1F3F4}"),
      ("\u{1F3F4}\u{200B}" + englandTags, "\u{1F3F4}"),
      ("\u{1F3F4}\u{E0001}" + englandTags, "\u{1F3F4}"),
      (Self.england + "\u{200D}\u{1F600}\u{E0068}\u{E007F}", Self.england + "\u{200D}\u{1F600}"),
    ]
    for (text, shown) in cases {
      XCTAssertEqual(
        Self.scalars(ProviderText.displayable(text)), Self.scalars(shown),
        Self.scalars(text).joined(separator: " "))
    }
  }

  /// The rule works on scalars, not Swift's grapheme clusters, and never
  /// normalises: a decomposed accent stays decomposed, and a kept flag or
  /// family is still one Character, so the panel truncates it whole.
  func testScalarsAreKeptAsWrittenAndJoinedEmojiStayOneCharacter() {
    let decomposed = "Cafe\u{301}"
    XCTAssertEqual(Self.scalars(ProviderText.displayable(decomposed)), Self.scalars(decomposed))
    XCTAssertEqual(ProviderText.displayable(Self.scotland).count, 1)
    let family = "\u{1F469}\u{200D}\u{1F469}\u{200D}\u{1F466}"
    XCTAssertEqual(ProviderText.displayable("\(family)\u{200D}\u{200D}").count, 1)
    // A hazard inside a family is gone and the family is still one emoji.
    XCTAssertEqual(
      ProviderText.displayable("\u{1F469}\u{200D}\u{202E}\u{1F469}\u{200D}\u{200B}\u{1F466}"),
      family)
  }

  /// Shown text is shown again unchanged, holds no control character, no
  /// two joiners or selectors in a row, and no tag outside a whole flag, for
  /// many random mixes of every kind of character the rule treats apart.
  func testShownTextIsStableAndHoldsNoTagOutsideAWholeFlag() {
    let alphabet: [Unicode.Scalar] = [
      "a", "1", " ", "\u{A0}", "\u{3000}", "\u{85}", "\u{1B}", "\u{9B}", "\u{202E}", "\u{200B}",
      "\u{AD}", "\u{3164}", "\u{200C}", "\u{200D}", "\u{FE0F}", "\u{FE0E}", "\u{E0100}",
      "\u{180B}", "\u{1F3F4}", "\u{E0067}", "\u{E0062}", "\u{E0065}", "\u{E006E}", "\u{E0073}",
      "\u{E0063}", "\u{E0074}", "\u{E007F}", "\u{E0001}", "\u{1F469}", "\u{301}", "\u{645}",
      "\u{2800}", "\u{FFFF}", "\u{E000}", "\u{5D0}",
    ]
    var generator = SystemRandomNumberGenerator()
    let flags = [Self.england, Self.scotland].map { flag in Array(flag.unicodeScalars) }
    for _ in 0..<4000 {
      let length = Int.random(in: 0..<48, using: &generator)
      var text = String.UnicodeScalarView()
      for _ in 0..<length {
        text.append(alphabet.randomElement(using: &generator) ?? "a")
      }
      let shown = ProviderText.displayable(String(text))
      XCTAssertEqual(ProviderText.displayable(shown), shown)
      let shownScalars = Array(shown.unicodeScalars)
      var index = 0
      while index < shownScalars.count {
        if let flag = flags.first(where: { flag in shownScalars[index...].starts(with: flag) }) {
          index += flag.count
          continue
        }
        let value = shownScalars[index].value
        XCTAssertFalse((0xE_0000...0xE_007F).contains(value), Self.scalars(shown).description)
        XCTAssertFalse(Self.isControl(value), Self.scalars(shown).description)
        if index > 0 {
          let previous = shownScalars[index - 1].value
          XCTAssertFalse(
            (previous == 0x200C || previous == 0x200D) && (value == 0x200C || value == 0x200D),
            Self.scalars(shown).description)
          XCTAssertFalse(
            Self.within(Self.selectors, previous) && Self.within(Self.selectors, value),
            Self.scalars(shown).description)
        }
        index += 1
      }
    }
  }

  /// One selector per visible character still carries one hidden byte (see
  /// the crate's `hidden_bytes_do_not_ride_one_selector_per_visible_character`).
  func testHiddenBytesDoNotRideOneSelectorPerVisibleCharacter() throws {
    let hidden = Array("focus the terminal".utf8)
    var text = String.UnicodeScalarView("Plan".unicodeScalars)
    for byte in hidden {
      let value = byte < 16 ? 0xFE00 + UInt32(byte) : 0xE_0100 + UInt32(byte) - 16
      text.append("\u{2800}")
      text.append(try XCTUnwrap(Unicode.Scalar(value)))
    }
    let recovered = ProviderText.displayable(String(text)).unicodeScalars.compactMap {
      scalar -> UInt8? in
      switch scalar.value {
      case 0xFE00...0xFE0F: return UInt8(scalar.value - 0xFE00)
      case 0xE_0100...0xE_01EF: return UInt8(scalar.value - 0xE_0100 + 16)
      default: return nil
      }
    }
    XCTAssertNotEqual(recovered, hidden)
  }
}
