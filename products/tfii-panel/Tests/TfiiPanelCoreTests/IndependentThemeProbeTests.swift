import Foundation
import TfiiPanelCore
import XCTest

/// Theme files written as raw JSON text, so every probe controls the exact
/// bytes: number spellings, escapes, duplicates and encodings that a JSON
/// encoder would never produce.
enum IndependentThemeText {
  /// Thyme's tokens: the colours, glow, outline, corner and fonts copied by
  /// hand from the Thyme clock's `internal/theme/theme.go` rather than from
  /// `shared/theme/thyme.json`, and the layout sizes Thyme lacks as chosen
  /// for the author gate.
  static let thymeTokens: [(name: String, value: String)] = [
    ("panel_fill", "\"#12131c\""),
    ("primary_text", "\"#f894f8\""),
    ("secondary_text", "\"#e48be6\""),
    ("dim_text", "\"#d583d7\""),
    ("divider_colour", "\"#d599d7\""),
    ("selection_fill", "\"#f894f8\""),
    ("selection_text", "\"#12131c\""),
    ("outline_colour", "\"#f59ef3\""),
    ("outline_width", "1.0"),
    ("glow_colour", "\"#f59ef3\""),
    ("glow_passes", "3"),
    ("glow_radius", "8.0"),
    ("glow_strength", "0.4"),
    ("corner_radius", "6.5"),
    ("font_family", "\"JetBrains Mono\""),
    ("query_font_size", "18.0"),
    ("title_font_size", "17.0"),
    ("detail_font_size", "14.0"),
    ("divider_width", "1.0"),
    ("panel_width", "640.0"),
    ("padding_horizontal", "27.0"),
    ("padding_vertical", "30.0"),
    ("query_to_divider", "25.0"),
    ("divider_to_list", "26.0"),
    ("row_pitch", "60.5"),
    ("title_to_context_baseline", "20.0"),
    ("icon_size", "16.0"),
    ("icon_to_text", "10.0"),
    ("selection_inset", "8.0"),
    ("selection_corner_radius", "6.5"),
    ("visible_rows", "5"),
  ]

  /// Every number token's bounds, written from the schema by hand.
  static let numberBounds: [(token: String, bounds: ClosedRange<Double>, acceptsSystem: Bool)] = [
    ("outline_width", 0.5...8, true), ("glow_radius", 1...16, false),
    ("glow_strength", 0...1, false), ("corner_radius", 0...48, true),
    ("query_font_size", 6...72, true), ("title_font_size", 6...72, true),
    ("detail_font_size", 6...72, true), ("divider_width", 0.5...4, false),
    ("panel_width", 320...1600, false), ("padding_horizontal", 0...64, false),
    ("padding_vertical", 0...64, false), ("query_to_divider", 0...64, false),
    ("divider_to_list", 0...64, false), ("row_pitch", 12...160, false),
    ("title_to_context_baseline", 6...80, false), ("icon_size", 8...64, false),
    ("icon_to_text", 0...64, false), ("selection_inset", 0...32, false),
    ("selection_corner_radius", 0...32, false),
  ]

  static let wholeNumberBounds: [(token: String, bounds: ClosedRange<Int>)] = [
    ("glow_passes", 1...4), ("visible_rows", 1...20),
  ]

  static func tokensText(
    replacing replacements: [String: String] = [:],
    removing removedNames: Set<String> = [],
    appending appendedMembers: [String] = []
  ) -> String {
    var members = thymeTokens.filter { token in !removedNames.contains(token.name) }.map {
      token in "\"\(token.name)\": \(replacements[token.name] ?? token.value)"
    }
    members += appendedMembers
    return "{" + members.joined(separator: ", ") + "}"
  }

  static func documentText(
    formatVersionText: String = "1",
    nameText: String = "\"Probe\"",
    tokensText: String = tokensText(),
    trailingMembers: [String] = []
  ) -> String {
    let members =
      [
        "\"format_version\": \(formatVersionText)",
        "\"name\": \(nameText)",
        "\"tokens\": \(tokensText)",
      ] + trailingMembers
    return "{" + members.joined(separator: ", ") + "}"
  }

  static func document(replacingToken tokenName: String, with valueText: String) -> String {
    documentText(tokensText: tokensText(replacing: [tokenName: valueText]))
  }

  static func load(_ text: String) -> Result<LoadedTheme, ThemeRefusal> {
    ThemeLoader.load(fileContents: Data(text.utf8))
  }

  /// The shared fixture's refusal, so a probe and a developer test report alike.
  static func refusal(
    _ fileContents: Data, file: StaticString = #filePath, line: UInt = #line
  ) -> ThemeRefusal? {
    ThemeFixtures.refusal(for: fileContents, file: file, line: line)
  }

  static func refusal(
    _ text: String, file: StaticString = #filePath, line: UInt = #line
  ) -> ThemeRefusal? {
    refusal(Data(text.utf8), file: file, line: line)
  }

  static func loaded(
    _ text: String, file: StaticString = #filePath, line: UInt = #line
  ) -> LoadedTheme? {
    switch load(text) {
    case .success(let loadedTheme):
      return loadedTheme
    case .failure(let refusal):
      XCTFail("expected the theme to load, but: \(refusal)", file: file, line: line)
      return nil
    }
  }

  /// A JSON number spelled with every digit needed to read back exactly.
  static func exactNumberText(_ number: Double) -> String {
    String(format: "%.17g", number)
  }

  /// A JSON string literal holding these scalars, each written as an escape,
  /// so controls and invisible characters survive into the file.
  static func escapedStringText(_ scalarValues: [UInt32]) -> String {
    var text = "\""
    for value in scalarValues {
      if value > 0xFFFF {
        let offset = value - 0x10000
        text += String(format: "\\u%04x\\u%04x", 0xD800 + (offset >> 10), 0xDC00 + (offset & 0x3FF))
      } else {
        text += String(format: "\\u%04x", value)
      }
    }
    return text + "\""
  }
}

/// WCAG 2.x relative luminance and contrast, written from the W3C definition
/// and not from `ThemeContrast`, so the two can be compared.
enum IndependentContrastFormula {
  static func channelLinear(_ channel: UInt8) -> Double {
    let srgb = Double(channel) / 255.0
    if srgb <= 0.04045 {
      return srgb / 12.92
    }
    return pow((srgb + 0.055) / 1.055, 2.4)
  }

  static func luminance(red: UInt8, green: UInt8, blue: UInt8) -> Double {
    0.2126 * channelLinear(red) + 0.7152 * channelLinear(green) + 0.0722 * channelLinear(blue)
  }

  static func ratio(_ first: ThemeColour, _ second: ThemeColour) -> Double {
    let firstLuminance = luminance(red: first.red, green: first.green, blue: first.blue)
    let secondLuminance = luminance(red: second.red, green: second.green, blue: second.blue)
    return (max(firstLuminance, secondLuminance) + 0.05)
      / (min(firstLuminance, secondLuminance) + 0.05)
  }
}

final class IndependentThemeProbeTests: XCTestCase {
  private typealias Text = IndependentThemeText

  private static func colour(_ hexadecimal: String) throws -> ThemeColour {
    try XCTUnwrap(ThemeColour(hexadecimal: hexadecimal))
  }

  private static let bothPreferences = ThemeAccessibilityPreferences(
    increasedContrast: true, reducedTransparency: true)
  private static let increasedContrastOnly = ThemeAccessibilityPreferences(
    increasedContrast: true, reducedTransparency: false)
  private static let reducedTransparencyOnly = ThemeAccessibilityPreferences(
    increasedContrast: false, reducedTransparency: true)

  // MARK: Thyme's values against theme.go and renderer.go

  func testTheShippedThymeFileHoldsThymesThemeGoValues() throws {
    let theme = try ThemeFixtures.loaded(ThemeFixtures.thymeFileContents()).theme
    XCTAssertEqual(theme.name, "Thyme")
    XCTAssertEqual(theme.panelFill, .specified(try Self.colour("#12131c")))  // PanelFill
    XCTAssertEqual(theme.primaryText, .specified(try Self.colour("#f894f8")))  // TimeText
    XCTAssertEqual(theme.secondaryText, .specified(try Self.colour("#e48be6")))  // DateText
    XCTAssertEqual(theme.dimText, .specified(try Self.colour("#d583d7")))  // ZoneLabelText
    XCTAssertEqual(theme.dividerColour, .specified(try Self.colour("#d599d7")))  // Divider
    XCTAssertEqual(theme.selectionFill, theme.primaryText)  // the row inverts
    XCTAssertEqual(theme.selectionText, theme.panelFill)
    XCTAssertEqual(theme.outline.colour, .specified(try Self.colour("#f59ef3")))  // Outline
    XCTAssertEqual(theme.glow.colour, theme.outline.colour)  // Glow = Outline
    XCTAssertEqual(theme.outline.width, .specified(1.0))  // OutlineWidth
    XCTAssertEqual(theme.cornerRadius, .specified(6.5))  // PanelCornerRadius
    XCTAssertEqual(theme.glow.passes, 3)  // GlowBoxPasses
    XCTAssertEqual(theme.glow.radius, 8.0)  // GlowBoxRadius
    XCTAssertEqual(theme.glow.strength, 0.4)  // GlowPeakAlpha
    XCTAssertEqual(theme.glow.reach, 24.0)  // GlowReach
    XCTAssertEqual(theme.fonts.family, .specified("JetBrains Mono"))
    XCTAssertEqual(theme.fonts.querySize, .specified(18.0))  // DateFontSize
    XCTAssertEqual(theme.fonts.titleSize, .specified(17.0))  // ZoneFontSize
    XCTAssertEqual(theme.layout.dividerWidth, 1.0)  // DividerWidth
    XCTAssertEqual(theme.layout.paddingHorizontal, 27.0)  // PaddingLeft and PaddingRight
    XCTAssertEqual(theme.layout.paddingVertical, 30.0)  // PaddingVertical
    XCTAssertEqual(theme.layout.queryToDivider, 25.0)  // TimeColumnToDivider
    XCTAssertEqual(theme.layout.dividerToList, 26.0)  // DividerToZones
    XCTAssertEqual(theme.layout.rowPitch, 20.0 + 26.5 + 14.0)  // baseline gap, ZoneRowPitch, and 14 by eye
    XCTAssertEqual(theme.layout.selectionCornerRadius, 6.5)  // PanelCornerRadius
  }

  /// The README's glow step by step, as Thyme's `internal/render/renderer.go`
  /// draws it: per pass, rows then columns, each value the mean of the
  /// 2r + 1 values around it, zero beyond the image; alpha is coverage times
  /// `glow_strength`. Run across one straight edge at 100 percent scale,
  /// where the column pass leaves each row unchanged.
  private static func glowAlphaAcrossAnEdge(theme: Theme) -> (alphas: [Double], edge: Int) {
    let margin = 80
    let inside = 200
    var coverage = [Double](repeating: 0, count: margin + inside + margin)
    for pixel in margin..<(margin + inside) { coverage[pixel] = 1 }
    let boxRadius = max(1, Int(theme.glow.radius.rounded(.down)))
    for _ in 0..<theme.glow.passes {
      var blurred = coverage
      for pixel in coverage.indices {
        let window = max(0, pixel - boxRadius)...min(coverage.count - 1, pixel + boxRadius)
        blurred[pixel] = coverage[window].reduce(0, +) / Double(2 * boxRadius + 1)
      }
      coverage = blurred
    }
    return (coverage.map { value in value * theme.glow.strength }, margin)
  }

  func testTheReadmesGlowReachesPassesTimesRadiusAndIsHalfStrengthAtTheEdge() throws {
    let theme = try ThemeFixtures.loaded(ThemeFixtures.thymeFileContents()).theme
    let (alphas, edge) = Self.glowAlphaAcrossAnEdge(theme: theme)
    // The outermost pixel with any glow is exactly the derived reach outside.
    let firstLit = try XCTUnwrap(alphas.firstIndex { alpha in alpha > 0 })
    XCTAssertEqual(Double(edge - firstLit), theme.glow.reach)
    // The peak alpha deep inside, and about half of it at the edge.
    XCTAssertEqual(alphas[edge + 100], 0.4, accuracy: 1e-12)
    XCTAssertEqual((alphas[edge - 1] + alphas[edge]) / 2, 0.2, accuracy: 0.01)
  }

  func testTheReachIsDerivedForEveryPassAndRadius() {
    for passes in 1...4 {
      for radius in [1.0, 1.5, 8.0, 16.0] {
        let text = Text.documentText(
          tokensText: Text.tokensText(replacing: [
            "glow_passes": "\(passes)", "glow_radius": Text.exactNumberText(radius),
          ]))
        XCTAssertEqual(Text.loaded(text)?.theme.glow.reach, Double(passes) * radius)
      }
    }
  }

  func testThymesRatiosMatchAnIndependentWCAGComputation() throws {
    let report = try ThemeFixtures.loaded(ThemeFixtures.thymeFileContents()).contrast
    let expectedRatios = [
      9.318751361807616, 8.043486172789542, 7.094703974460929, 9.318751361807616,
      9.745592645634298, 8.248218384454203, 9.318751361807616,
    ]
    XCTAssertEqual(report.findings.count, expectedRatios.count)
    for (finding, expectedRatio) in zip(report.findings, expectedRatios) {
      guard case .meets(let ratio) = finding.verdict else {
        XCTFail(finding.description)
        continue
      }
      XCTAssertEqual(ratio, expectedRatio, accuracy: 1e-9, finding.description)
    }
  }

  func testTheRatioAgreesWithAnIndependentFormulaAcrossManyColours() {
    // A fixed linear congruential sequence, so a failure always reproduces.
    var state: UInt64 = 0x5EED_1234
    func nextChannel() -> UInt8 {
      state = state &* 6_364_136_223_846_793_005 &+ 1_442_695_040_888_963_407
      return UInt8(truncatingIfNeeded: state >> 56)
    }
    for _ in 0..<5000 {
      let first = ThemeColour(red: nextChannel(), green: nextChannel(), blue: nextChannel())
      let second = ThemeColour(red: nextChannel(), green: nextChannel(), blue: nextChannel())
      XCTAssertEqual(
        ThemeContrast.ratio(between: first, and: second),
        IndependentContrastFormula.ratio(first, second), accuracy: 1e-12)
    }
    for channel in UInt8.min...UInt8.max {
      let grey = ThemeColour(red: channel, green: channel, blue: channel)
      XCTAssertEqual(
        ThemeContrast.relativeLuminance(of: grey),
        IndependentContrastFormula.luminance(red: channel, green: channel, blue: channel),
        accuracy: 1e-15)
    }
  }

  // MARK: Size bound

  static func padded(_ text: String, toByteCount byteCount: Int) -> String {
    text + String(repeating: " ", count: byteCount - text.utf8.count)
  }

  func testAFileOfExactlyTheBoundInBytesWithAMultibyteNameLoads() {
    // 64 four byte scalars: 64 characters, 256 bytes.
    let name = String(repeating: "\u{1F33F}", count: Theme.maximumNameCharacters)
    let text = Self.padded(
      Text.documentText(nameText: "\"\(name)\""), toByteCount: ThemeLoader.maximumFileBytes)
    XCTAssertEqual(Data(text.utf8).count, 16_384)
    XCTAssertEqual(Text.loaded(text)?.theme.name, name)
  }

  func testOneByteOverTheBoundIsRefusedCountingBytesNotCharacters() {
    let notes = (0..<14).map { noteIndex in
      "\"\(Text.thymeTokens[noteIndex].name)\": \""
        + String(repeating: "\u{1F33F}", count: Theme.maximumNoteCharacters) + "\""
    }
    let withinBound = Text.documentText(
      trailingMembers: ["\"notes\": {" + notes.joined(separator: ", ") + "}"])
    XCTAssertLessThan(withinBound.utf8.count, ThemeLoader.maximumFileBytes)
    let text = Self.padded(withinBound, toByteCount: ThemeLoader.maximumFileBytes + 1)
    // Fewer characters than the bound, but one byte over it.
    XCTAssertLessThan(text.count, ThemeLoader.maximumFileBytes)
    XCTAssertEqual(
      Text.refusal(text)?.reason, .fileTooLarge(byteCount: ThemeLoader.maximumFileBytes + 1))
    XCTAssertNotNil(Text.loaded(Self.padded(withinBound, toByteCount: 16_384)))
  }

  func testAnOversizedFileOfGarbageIsRefusedForItsSizeNotItsContent() {
    let garbage = Data(repeating: 0xFF, count: ThemeLoader.maximumFileBytes + 1)
    XCTAssertEqual(Text.refusal(garbage)?.category, .fileTooLarge)
  }

  // MARK: Tokens present, missing and extra

  func testEachTokenMissingInTurnIsRefusedNamingIt() {
    XCTAssertEqual(Text.thymeTokens.count, ThemeTokenName.allCases.count)
    for token in Text.thymeTokens {
      let text = Text.documentText(tokensText: Text.tokensText(removing: [token.name]))
      XCTAssertEqual(Text.refusal(text)?.reason, .missingField("tokens.\(token.name)"), token.name)
    }
  }

  func testTheFirstFormatsGlowReachIsNowAnUnknownToken() {
    let text = Text.documentText(
      tokensText: Text.tokensText(appending: ["\"glow_reach\": 24.0"]))
    XCTAssertEqual(Text.refusal(text)?.reason, .unknownField("tokens.glow_reach"))
  }

  func testAnUnknownFieldIsRefusedAtEveryLevel() {
    XCTAssertEqual(
      Text.refusal(Text.documentText(trailingMembers: ["\"author\": \"x\""]))?.reason,
      .unknownField("author"))
    XCTAssertEqual(
      Text.refusal(
        Text.documentText(tokensText: Text.tokensText(appending: ["\"Panel_fill\": \"#000000\""]))
      )?.reason, .unknownField("tokens.Panel_fill"))
    XCTAssertEqual(
      Text.refusal(Text.documentText(trailingMembers: ["\"notes\": {\"glow\": \"x\"}"]))?.reason,
      .unknownField("notes.glow"))
  }

  func testAnEmptyObjectIsRefusedForItsMissingVersionFirst() {
    XCTAssertEqual(Text.refusal("{}")?.reason, .missingField("format_version"))
    XCTAssertEqual(
      Text.refusal(Text.documentText(tokensText: "{}"))?.reason, .missingField("tokens.panel_fill"))
  }

  // MARK: Duplicates

  func testADuplicateIsRefusedAtEveryLevel() {
    XCTAssertEqual(
      Text.refusal(Text.documentText(trailingMembers: ["\"name\": \"Other\""]))?.reason,
      .duplicateField("name"))
    XCTAssertEqual(
      Text.refusal(
        Text.documentText(tokensText: Text.tokensText(appending: ["\"visible_rows\": 2"]))
      )?.reason, .duplicateField("tokens.visible_rows"))
    XCTAssertEqual(
      Text.refusal(
        Text.documentText(trailingMembers: ["\"notes\": {\"dim_text\": \"a\", \"dim_text\": \"b\"}"]
        )
      )?.reason, .duplicateField("notes.dim_text"))
  }

  func testADuplicateWrittenWithAnEscapeIsRefusedNamingTheToken() {
    let tokens = Text.tokensText(appending: ["\"panel\\u005ffill\": \"#ffffff\""])
    let refusal = Text.refusal(Text.documentText(tokensText: tokens))
    XCTAssertTrue(refusal?.field?.hasPrefix("tokens.") ?? false, String(describing: refusal))
    XCTAssertNotNil(Text.refusal(Text.documentText(trailingMembers: ["\"na\\u006de\": \"B\""])))
  }

  func testADuplicateAfterAStringHoldingStructuralCharactersIsStillFound() {
    let notes =
      "\"notes\": {\"panel_fill\": \"a \\\"quoted\\\", {brace} [bracket]\", \"panel_fill\": \"b\"}"
    XCTAssertEqual(
      Text.refusal(Text.documentText(trailingMembers: [notes]))?.reason,
      .duplicateField("notes.panel_fill"))
  }

  func testTheSameNameInsideAnArrayIsNotTakenForAnObjectName() {
    let text = Text.document(
      replacingToken: "font_family", with: "[\"panel_fill\", \"panel_fill\"]")
    XCTAssertEqual(Text.refusal(text)?.category, .malformedValue)
  }

  // MARK: system where it is not allowed

  func testSystemIsRefusedForEveryGlowAndLayoutToken() {
    let refusing =
      Text.numberBounds.filter { entry in !entry.acceptsSystem }.map(\.token)
      + Text.wholeNumberBounds.map(\.token)
    XCTAssertEqual(refusing.count, 16)
    for tokenName in refusing {
      XCTAssertEqual(
        Text.refusal(Text.document(replacingToken: tokenName, with: "\"system\""))?.field,
        "tokens.\(tokenName)")
    }
    XCTAssertEqual(
      Text.refusal(Text.documentText(formatVersionText: "\"system\""))?.field, "format_version")
  }

  func testSystemIsAcceptedOnlyInLowerCase() {
    for spelling in ["\"System\"", "\"SYSTEM\"", "\" system\"", "\"system \""] {
      XCTAssertEqual(
        Text.refusal(Text.document(replacingToken: "panel_fill", with: spelling))?.field,
        "tokens.panel_fill", spelling)
      XCTAssertEqual(
        Text.refusal(Text.document(replacingToken: "outline_width", with: spelling))?.field,
        "tokens.outline_width", spelling)
    }
    XCTAssertEqual(
      Text.loaded(Text.document(replacingToken: "outline_width", with: "\"system\""))?.theme.outline
        .width, .system)
  }

  // MARK: Colours

  func testColoursOtherThanSixDigitsAfterAHashAreRefused() {
    let refusedSpellings = [
      "\"#fff\"", "\"#12131cff\"", "\"12131c\"", "\"#12131c \"", "\" #12131c\"", "\"#12 31c\"",
      "\"#gggggg\"", "\"##12131\"", "\"#\"", "\"\"",
      "\"#\u{FF11}\u{FF12}\u{FF13}\u{FF11}\u{FF13}c\"", "\"#12131c\\u0000\"", "0", "null", "[]",
    ]
    for spelling in refusedSpellings {
      let refusal = Text.refusal(Text.document(replacingToken: "selection_fill", with: spelling))
      XCTAssertEqual(refusal?.field, "tokens.selection_fill", spelling)
      XCTAssertEqual(refusal?.category, .malformedValue, spelling)
    }
  }

  func testAColourWrittenWithAnEscapedHashOrUpperCaseIsTheSameColour() {
    let expected = ThemeSetting.specified(ThemeColour(red: 0x12, green: 0x13, blue: 0x1C))
    for spelling in ["\"\\u002312131c\"", "\"#12131C\""] {
      XCTAssertEqual(
        Text.loaded(Text.document(replacingToken: "panel_fill", with: spelling))?.theme.panelFill,
        expected, spelling)
    }
  }

  // MARK: Numbers

  func testEveryNumberIsAcceptedAtItsBoundsAndRefusedJustPastThem() {
    XCTAssertEqual(
      Text.numberBounds.count + Text.wholeNumberBounds.count,
      ThemeTokenName.allCases.filter { token in
        if case .number = token.kind { return true }
        if case .wholeNumber = token.kind { return true }
        return false
      }.count)
    for (token, bounds, _) in Text.numberBounds {
      for accepted in [bounds.lowerBound, bounds.upperBound] {
        XCTAssertNotNil(
          Text.loaded(Text.document(replacingToken: token, with: Text.exactNumberText(accepted))),
          "\(token) \(accepted)")
      }
      for refused in [bounds.lowerBound.nextDown, bounds.upperBound.nextUp] {
        XCTAssertEqual(
          Text.refusal(Text.document(replacingToken: token, with: Text.exactNumberText(refused)))?
            .field, "tokens.\(token)", "\(token) \(refused)")
      }
    }
  }

  func testEveryWholeNumberAtItsBoundsInEitherSpellingAndNothingPastOrBetween() {
    for (token, bounds) in Text.wholeNumberBounds {
      for accepted in [
        "\(bounds.lowerBound)", "\(bounds.upperBound)", "\(bounds.upperBound).0",
        "\(bounds.lowerBound)e0", "\(bounds.lowerBound).000",
      ] {
        XCTAssertNotNil(
          Text.loaded(Text.document(replacingToken: token, with: accepted)), "\(token) \(accepted)")
      }
      let refusedSpellings = [
        "\(bounds.lowerBound - 1)", "\(bounds.upperBound + 1)", "1.5",
        Text.exactNumberText(Double(bounds.upperBound).nextUp),
        Text.exactNumberText(Double(bounds.lowerBound).nextDown), "-0", "1e300", "1e400",
        "\"2\"", "true", "null",
      ]
      for refused in refusedSpellings {
        XCTAssertEqual(
          Text.refusal(Text.document(replacingToken: token, with: refused))?.field,
          "tokens.\(token)", "\(token) \(refused)")
      }
    }
  }

  func testNumbersThatAreNotFiniteOrNotNumbersAreRefused() {
    let refusedSpellings = [
      "1e400", "-1e400", "NaN", "Infinity", "\"1\"", "\"24.0\"", "true", "null", "{}", "[1]",
      "0x10", "+1", "01", ".5", "1.",
    ]
    for (token, _, _) in Text.numberBounds {
      for spelling in refusedSpellings {
        XCTAssertNotNil(
          Text.refusal(Text.document(replacingToken: token, with: spelling)), "\(token) \(spelling)"
        )
      }
    }
  }

  func testNegativeZeroIsTheLowerBoundOfZero() {
    // JSON Schema compares numbers by value, so -0 meets a minimum of 0.
    for (token, bounds, _) in Text.numberBounds where bounds.lowerBound == 0 {
      XCTAssertNotNil(Text.loaded(Text.document(replacingToken: token, with: "-0")), token)
    }
    XCTAssertNotNil(Text.refusal(Text.document(replacingToken: "outline_width", with: "-0")))
  }

  func testAFormatVersionOtherThanOneIsRefusedWithoutRepeatingIt() {
    for spelling in ["0", "2", "-1", "1.5", "\"1\"", "true", "null", "99999999999999999999999"] {
      let refusal = Text.refusal(Text.documentText(formatVersionText: spelling))
      XCTAssertEqual(refusal?.field, "format_version", spelling)
    }
  }

  /// The README: a whole number may be written 3 or 3.0, and the schema's
  /// `const: 1` is met by 1.0, which JSON Schema compares by value.
  func testAFormatVersionOfOneWrittenAsOnePointZeroIsVersionOne() {
    XCTAssertNotNil(Text.loaded(Text.documentText(formatVersionText: "1.0")))
  }

  // MARK: Structure and encoding

  private static func nestedNote(depth arrayDepth: Int) -> String {
    String(repeating: "[", count: arrayDepth) + String(repeating: "]", count: arrayDepth)
  }

  func testNestingPastTheScansBoundIsRefusedAsMalformed() {
    let atBound = Text.documentText(
      trailingMembers: ["\"notes\": {\"dim_text\": \(Self.nestedNote(depth: 6))}"])
    XCTAssertEqual(Text.refusal(atBound)?.category, .malformedValue)
    let pastBound = Text.documentText(
      trailingMembers: ["\"notes\": {\"dim_text\": \(Self.nestedNote(depth: 7))}"])
    XCTAssertEqual(Text.refusal(pastBound)?.category, .malformedDocument)
    XCTAssertEqual(Text.refusal(Self.nestedNote(depth: 8000))?.category, .malformedDocument)
  }

  private static func thymeText() throws -> String {
    String(decoding: try ThemeFixtures.thymeFileContents(), as: UTF8.self)
  }

  func testAByteOrderMarkIsRefusedAsMalformed() throws {
    let bytes = [UInt8]([0xEF, 0xBB, 0xBF]) + Array(try Self.thymeText().utf8)
    XCTAssertEqual(Text.refusal(Data(bytes))?.category, .malformedDocument)
    // Nor anywhere else outside a string.
    let afterSpace = [UInt8]([0x20, 0xEF, 0xBB, 0xBF]) + Array(try Self.thymeText().utf8)
    XCTAssertEqual(Text.refusal(Data(afterSpace))?.category, .malformedDocument)
  }

  func testEveryOtherUnicodeEncodingIsRefusedAsMalformed() throws {
    let text = try Self.thymeText()
    let encodings: [String.Encoding] = [
      .utf16LittleEndian, .utf16BigEndian, .utf16, .utf32, .utf32LittleEndian, .utf32BigEndian,
    ]
    for encoding in encodings {
      let fileContents = try XCTUnwrap(text.data(using: encoding))
      let expected: ThemeRefusalCategory =
        fileContents.count > ThemeLoader.maximumFileBytes ? .fileTooLarge : .malformedDocument
      XCTAssertEqual(Text.refusal(fileContents)?.category, expected, String(describing: encoding))
    }
  }

  func testANulByteAnywhereIsRefusedAsMalformed() throws {
    var bytes = Array(try Self.thymeText().utf8)
    bytes.append(0)
    XCTAssertEqual(Text.refusal(Data(bytes))?.category, .malformedDocument)
    XCTAssertEqual(Text.refusal(Data([0]))?.category, .malformedDocument)
  }

  func testInvalidUTF8IsRefused() {
    for invalid: [UInt8] in [
      [0xC3, 0x28], [0xFF], [0xED, 0xA0, 0x80], [0xC0, 0xAF], [0xF4, 0x90],
    ] {
      let prefix = Array("{\"format_version\": 1, \"name\": \"A".utf8)
      let suffix = Array(("\", \"tokens\": " + Text.tokensText() + "}").utf8)
      XCTAssertEqual(
        Text.refusal(Data(prefix + invalid + suffix))?.category, .malformedDocument, "\(invalid)")
    }
  }

  func testAnEmptyFileAndTrailingTextAreRefused() {
    XCTAssertEqual(Text.refusal(Data())?.category, .malformedDocument)
    XCTAssertNotNil(Text.refusal(Text.documentText() + " {}"))
    XCTAssertNotNil(Text.refusal(Text.documentText() + ","))
    XCTAssertNotNil(Text.refusal("[" + Text.documentText() + "]"))
    XCTAssertNotNil(Text.refusal(Text.documentText() + "}"))
  }

  // MARK: Refusal text

  static let marker = "Zq9SECRETVALUE"

  static var refusedFiles: [Data] {
    let texts = [
      Text.document(replacingToken: "panel_fill", with: "\"\(marker)\""),
      Text.document(replacingToken: "font_family", with: "\"\(marker)\\u0001\""),
      Text.document(
        replacingToken: "font_family", with: "\"" + String(repeating: marker, count: 20) + "\""),
      Text.document(replacingToken: "glow_radius", with: "987654321"),
      Text.document(replacingToken: "visible_rows", with: "987654321"),
      Text.document(replacingToken: "query_font_size", with: "\"\(marker)\""),
      Text.documentText(nameText: "\"\(marker)\\u0007\""),
      Text.documentText(nameText: "\"\(marker)\\u202e\""),
      Text.documentText(nameText: "\"" + String(repeating: marker, count: 10) + "\""),
      Text.documentText(trailingMembers: ["\"notes\": {\"dim_text\": \"\(marker)\\n\"}"]),
      Text.documentText(trailingMembers: ["\"\(marker)-\": 1"]),
      Text.documentText(trailingMembers: ["\"" + String(repeating: marker, count: 5) + "\": 1"]),
      Text.documentText(tokensText: Text.tokensText(appending: ["\"\(marker)\\u0041\": 1"])),
      Text.documentText(formatVersionText: "987654321"),
      Text.documentText(formatVersionText: "\"\(marker)\""),
      "\"\(marker)\"",
      "{\"\(marker)\" 1}",
    ]
    return texts.map { text in Data(text.utf8) }
  }

  func testNoRefusalRepeatsAValueFromTheFile() {
    for fileContents in Self.refusedFiles {
      guard let refusal = Text.refusal(fileContents) else { continue }
      let shown = refusal.description + " " + (refusal.field ?? "")
      XCTAssertFalse(shown.contains(Self.marker), shown)
      XCTAssertFalse(shown.contains("987654321"), shown)
    }
  }

  // MARK: Contrast

  /// #7d7d7d on Thyme's panel fill is 4.49:1: enough for large text, not normal.
  private static func primaryAt(querySize: String, titleSize: String) -> String {
    Text.documentText(
      tokensText: Text.tokensText(replacing: [
        "primary_text": "\"#7d7d7d\"", "query_font_size": querySize, "title_font_size": titleSize,
      ]))
  }

  private static func primaryFinding(_ text: String) -> ThemeContrastFinding? {
    Text.loaded(text)?.contrast.findings.first { finding in finding.foreground == .primaryText }
  }

  func testTwentyFourUnitsIsLargeTextAndJustUnderIsNot() {
    let large = Self.primaryFinding(Self.primaryAt(querySize: "24", titleSize: "24.0"))
    XCTAssertEqual(large?.requirement, .largeText)
    if case .meets = large?.verdict {} else { XCTFail(String(describing: large)) }

    let oneNormal = Self.primaryFinding(Self.primaryAt(querySize: "24", titleSize: "23"))
    XCTAssertEqual(oneNormal?.requirement, .normalText)
    if case .below = oneNormal?.verdict {} else { XCTFail(String(describing: oneNormal)) }

    let justUnder = Self.primaryFinding(
      Self.primaryAt(querySize: Text.exactNumberText(24.0.nextDown), titleSize: "72"))
    XCTAssertEqual(justUnder?.requirement, .normalText)
  }

  func testEveryTextPairUsesItsOwnSizesForTheLargeTextRule() {
    let dimLarge = Text.loaded(
      Text.documentText(
        tokensText: Text.tokensText(replacing: [
          "dim_text": "\"#7d7d7d\"", "query_font_size": "24", "detail_font_size": "24",
          "title_font_size": "6",
        ])))
    let dimFinding = dimLarge?.contrast.findings.first { finding in finding.foreground == .dimText }
    XCTAssertEqual(dimFinding?.requirement, .largeText)
    let selectionLarge = Text.loaded(
      Text.documentText(
        tokensText: Text.tokensText(replacing: [
          "title_font_size": "30", "detail_font_size": "24", "query_font_size": "6",
        ])))
    let selectionFinding = selectionLarge?.contrast.findings.first { finding in
      finding.foreground == .selectionText
    }
    XCTAssertEqual(selectionFinding?.requirement, .largeText)
  }

  func testARatioJustUnderFourAndAHalfWarnsAndIsShownCut() {
    // #efefef on #6d6d6d is 4.49995:1, which rounds to 4.50 but is below.
    let text = Text.documentText(
      tokensText: Text.tokensText(replacing: [
        "panel_fill": "\"#6d6d6d\"", "secondary_text": "\"#efefef\"",
      ]))
    let warning = Text.loaded(text)?.warnings.first { finding in
      finding.foreground == .secondaryText
    }
    XCTAssertEqual(warning?.requirement, .normalText)
    XCTAssertTrue(
      warning?.description.contains("4.49:1, below 4.5:1") ?? false, String(describing: warning))
  }

  func testARatioJustEitherSideOfThreeToOneForNonText() {
    // #666666 on #1b1b1b is 2.9998:1; #6d6d6d on #242424 is 3.000004:1.
    let below = Text.loaded(
      Text.documentText(
        tokensText: Text.tokensText(replacing: [
          "panel_fill": "\"#1b1b1b\"", "outline_colour": "\"#666666\"",
        ])))
    let outlineBelow = below?.warnings.first { finding in finding.foreground == .outlineColour }
    XCTAssertTrue(
      outlineBelow?.description.contains("2.99:1, below 3:1 for non text") ?? false,
      String(describing: outlineBelow))
    let meets = Text.loaded(
      Text.documentText(
        tokensText: Text.tokensText(replacing: [
          "panel_fill": "\"#242424\"", "outline_colour": "\"#6d6d6d\"",
        ])))
    XCTAssertFalse(
      meets?.warnings.contains { finding in finding.foreground == .outlineColour } ?? true)
  }

  func testIdenticalColoursAreOneToOneAndWarn() {
    let text = Text.document(replacingToken: "selection_text", with: "\"#f894f8\"")
    let warning = Text.loaded(text)?.warnings.first { finding in
      finding.foreground == .selectionText
    }
    XCTAssertEqual(warning?.verdict, .below(ratio: 1))
    XCTAssertTrue(
      warning?.description.contains("selection_text on selection_fill is 1.00:1") ?? false,
      String(describing: warning))
  }

  // MARK: Accessibility overrides

  private static func theme(outlineWidth: String) -> Theme? {
    Text.loaded(
      Text.documentText(
        tokensText: Text.tokensText(replacing: [
          "outline_width": outlineWidth, "glow_passes": "4", "glow_radius": "16",
          "glow_strength": "1",
        ])))?.theme
  }

  func testEachPreferenceAndBothTurnTheGlowOffAndLeaveASystemWidthAlone() throws {
    let theme = try XCTUnwrap(Self.theme(outlineWidth: "\"system\""))
    XCTAssertTrue(theme.glow.isDrawn)
    XCTAssertEqual(theme.effective(under: .none), theme)
    for preferences in [
      Self.increasedContrastOnly, Self.reducedTransparencyOnly, Self.bothPreferences,
    ] {
      let effective = theme.effective(under: preferences)
      XCTAssertFalse(effective.glow.isDrawn)
      XCTAssertEqual(effective.outline.width, .system)
      var expected = theme
      expected.glow.strength = 0
      XCTAssertEqual(effective, expected)
    }
  }

  func testEachPreferenceWidensAHalfUnitOutlineToOneAndKeepsAWideOne() throws {
    let hairline = try XCTUnwrap(Self.theme(outlineWidth: "0.5"))
    let wide = try XCTUnwrap(Self.theme(outlineWidth: "8"))
    for preferences in [
      Self.increasedContrastOnly, Self.reducedTransparencyOnly, Self.bothPreferences,
    ] {
      XCTAssertEqual(hairline.effective(under: preferences).outline.width, .specified(1))
      XCTAssertEqual(wide.effective(under: preferences).outline.width, .specified(8))
      let once = hairline.effective(under: preferences)
      XCTAssertEqual(once.effective(under: preferences), once)
    }
    XCTAssertEqual(hairline.effective(under: .none).outline.width, .specified(0.5))
  }

  // MARK: Selection semantics

  func testTheLastGoodThemeSurvivesEveryKindOfRefusal() throws {
    var selection = ThemeSelection(
      startingWith: try ThemeFixtures.loaded(ThemeFixtures.thymeFileContents()))
    let lowContrast = Text.document(replacingToken: "dim_text", with: "\"#12131d\"")
    guard case .applied(let applied) = selection.offer(fileContents: Data(lowContrast.utf8)) else {
      return XCTFail("a low contrast theme must be applied")
    }
    XCTAssertEqual(selection.current, applied)
    XCTAssertEqual(applied.warnings.map(\.foreground), [.dimText])
    XCTAssertTrue(applied.warnings.first?.description.contains("dim_text on panel_fill") ?? false)
    for fileContents in Self.refusedFiles {
      guard case .refused = selection.offer(fileContents: fileContents) else {
        XCTFail("expected a refusal")
        continue
      }
      XCTAssertEqual(selection.current, applied)
    }
    _ = selection.offer(
      fileContents: Data(repeating: 0x7B, count: ThemeLoader.maximumFileBytes + 1))
    XCTAssertEqual(selection.current, applied)
    let thyme = try ThemeFixtures.loaded(ThemeFixtures.thymeFileContents())
    let thymeFileContents = try ThemeFixtures.thymeFileContents()
    guard case .refused(let refusal) = selection.offer(fileContents: thymeFileContents) else {
      return XCTFail("a copy of Thyme offered as a user theme must be refused")
    }
    XCTAssertEqual(refusal.category, .builtInName)
    XCTAssertEqual(selection.current, applied)
    selection.selectBuiltIn(thyme)
    XCTAssertEqual(selection.current, thyme)
  }

  // MARK: Format completeness

  /// Section 13: no size is written in either panel's code, so every layout
  /// size the README names is a token.
  func testTheFormatHoldsEveryLayoutSize() {
    let layoutTokens = [
      "divider_width", "panel_width", "padding_horizontal", "padding_vertical",
      "query_to_divider", "divider_to_list", "row_pitch", "title_to_context_baseline",
      "icon_size", "icon_to_text", "selection_inset", "selection_corner_radius", "visible_rows",
    ]
    for token in layoutTokens {
      XCTAssertNotNil(ThemeTokenName(rawValue: token), token)
    }
  }
}
