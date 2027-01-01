import Foundation
import TfiiPanelCore
import XCTest

/// Fixtures every theme test file shares (datum 0.7).
enum ThemeFixtures {
  /// The repository's `shared/theme` folder, found from this file until the
  /// package bundles the theme files as resources.
  static var sharedThemeDirectory: URL {
    var directory = URL(fileURLWithPath: #filePath)
    // TfiiPanelCoreTests, Tests, tfii-panel, products, then the repository.
    for _ in 0..<5 {
      directory.deleteLastPathComponent()
    }
    return directory.appendingPathComponent("shared").appendingPathComponent("theme")
  }

  static func fileContents(named fileName: String) throws -> Data {
    try Data(contentsOf: sharedThemeDirectory.appendingPathComponent(fileName))
  }

  static func thymeFileContents() throws -> Data {
    try fileContents(named: BuiltInTheme.thyme.fileName)
  }

  static func systemFileContents() throws -> Data {
    try fileContents(named: BuiltInTheme.system.fileName)
  }

  static func thymeDocument() throws -> [String: Any] {
    let parsed = try JSONSerialization.jsonObject(with: thymeFileContents())
    return try XCTUnwrap(parsed as? [String: Any])
  }

  static func encoded(_ document: [String: Any]) throws -> Data {
    try JSONSerialization.data(withJSONObject: document, options: [.sortedKeys])
  }

  /// A theme file with one token replaced, for the refusal and contrast tests.
  static func fileContents(
    _ fileContents: Data, replacingToken tokenName: String, with value: Any
  ) throws -> Data {
    var document = try XCTUnwrap(JSONSerialization.jsonObject(with: fileContents) as? [String: Any])
    var tokens = try XCTUnwrap(document["tokens"] as? [String: Any])
    tokens[tokenName] = value
    document["tokens"] = tokens
    return try encoded(document)
  }

  static func thymeFileContents(replacingToken tokenName: String, with value: Any) throws -> Data {
    try fileContents(thymeFileContents(), replacingToken: tokenName, with: value)
  }

  /// The name user theme fixtures carry, since a user theme may not take a
  /// built in theme's name.
  static let userThemeName = "Violet Probe"

  /// Thyme's file renamed, so it loads as a user theme.
  static func userThemeFileContents() throws -> Data {
    var document = try thymeDocument()
    document["name"] = userThemeName
    return try encoded(document)
  }

  static func userThemeFileContents(replacingToken tokenName: String, with value: Any) throws
    -> Data
  {
    try fileContents(userThemeFileContents(), replacingToken: tokenName, with: value)
  }

  static func thymeFileContents(removingToken tokenName: String) throws -> Data {
    var document = try thymeDocument()
    var tokens = try XCTUnwrap(document["tokens"] as? [String: Any])
    tokens.removeValue(forKey: tokenName)
    document["tokens"] = tokens
    return try encoded(document)
  }

  static func loaded(_ fileContents: Data) throws -> LoadedTheme {
    try ThemeLoader.load(fileContents: fileContents).get()
  }

  static func refusal(
    for fileContents: Data,
    file: StaticString = #filePath,
    line: UInt = #line
  ) -> ThemeRefusal? {
    switch ThemeLoader.load(fileContents: fileContents) {
    case .success(let loadedTheme):
      XCTFail("expected a refusal, but \(loadedTheme.theme.name) loaded", file: file, line: line)
      return nil
    case .failure(let refusal):
      return refusal
    }
  }
}

/// In seconds, what stands behind a theme's loading, only to end a test whose
/// load never ends. It is never how a test passes.
let themeLoadBackstop = 30.0

final class ThemeLoaderTests: XCTestCase {
  // MARK: Built in themes

  func testThymeParses() throws {
    let loadedTheme = try ThemeFixtures.loaded(ThemeFixtures.thymeFileContents())
    XCTAssertEqual(loadedTheme.theme.name, "Thyme")
  }

  func testSystemParses() throws {
    let loadedTheme = try ThemeFixtures.loaded(ThemeFixtures.systemFileContents())
    XCTAssertEqual(loadedTheme.theme.name, "System")
  }

  /// Every value below is copied from Thyme's `internal/theme/theme.go`, read
  /// on 12 December 2026, rather than read from that file, because Thyme is a
  /// separate repository that CI does not check out. Each comment names the
  /// Go identifier the value comes from. The theme file itself is now the
  /// Thyme theme's release 1.1.0 (`shared/theme/README.md`), with these values.
  func testThymeValuesEqualThymesThemeGo() throws {
    let theme = try ThemeFixtures.loaded(ThemeFixtures.thymeFileContents()).theme
    // `PanelFill = color.RGBA{R: 0x12, G: 0x13, B: 0x1c, A: 0xff}`
    let panelFill = ThemeColour(red: 0x12, green: 0x13, blue: 0x1c)
    // `TimeText = color.RGBA{R: 0xf8, G: 0x94, B: 0xf8, A: 0xff}`
    let timeText = ThemeColour(red: 0xf8, green: 0x94, blue: 0xf8)
    // `DateText = color.RGBA{R: 0xe4, G: 0x8b, B: 0xe6, A: 0xff}`
    let dateText = ThemeColour(red: 0xe4, green: 0x8b, blue: 0xe6)
    // `ZoneLabelText = color.RGBA{R: 0xd5, G: 0x83, B: 0xd7, A: 0xff}`
    let zoneLabelText = ThemeColour(red: 0xd5, green: 0x83, blue: 0xd7)
    // `Outline = color.RGBA{R: 0xf5, G: 0x9e, B: 0xf3, A: 0xff}`, and `Glow = Outline`
    let outline = ThemeColour(red: 0xf5, green: 0x9e, blue: 0xf3)
    // `Divider = color.RGBA{R: 0xd5, G: 0x99, B: 0xd7, A: 0xff}`
    let divider = ThemeColour(red: 0xd5, green: 0x99, blue: 0xd7)

    XCTAssertEqual(theme.panelFill, .specified(panelFill))
    XCTAssertEqual(theme.primaryText, .specified(timeText))
    XCTAssertEqual(theme.secondaryText, .specified(dateText))
    XCTAssertEqual(theme.dimText, .specified(zoneLabelText))
    XCTAssertEqual(theme.dividerColour, .specified(divider))
    // The selected row inverts: the panel fill colour on the violet.
    XCTAssertEqual(theme.selectionFill, .specified(timeText))
    XCTAssertEqual(theme.selectionText, .specified(panelFill))
    XCTAssertEqual(theme.outline.colour, .specified(outline))
    // `OutlineWidth = 1.0`
    XCTAssertEqual(theme.outline.width, .specified(1.0))
    XCTAssertEqual(theme.glow.colour, .specified(outline))
    // `GlowBoxPasses = 3`
    XCTAssertEqual(theme.glow.passes, 3)
    // `GlowBoxRadius = 8.0`
    XCTAssertEqual(theme.glow.radius, 8.0)
    // `GlowReach = GlowBoxPasses * GlowBoxRadius`, derived, not a token
    XCTAssertEqual(theme.glow.reach, 24.0)
    // `GlowPeakAlpha = 0.4`
    XCTAssertEqual(theme.glow.strength, 0.4)
    // `PanelCornerRadius = 6.5`
    XCTAssertEqual(theme.cornerRadius, .specified(6.5))
    // third_party/jetbrainsmono: JetBrains Mono Regular, named only, not bundled yet.
    XCTAssertEqual(theme.fonts.family, .specified("JetBrains Mono"))
    // `DateFontSize = 18.0`
    XCTAssertEqual(theme.fonts.querySize, .specified(18.0))
    // `ZoneFontSize = 17.0`
    XCTAssertEqual(theme.fonts.titleSize, .specified(17.0))
    // Not in Thyme: the panel's own choice, subject to the WE9 author gate.
    XCTAssertEqual(theme.fonts.detailSize, .specified(14.0))
  }

  /// Layout values copied from Thyme's `internal/theme/theme.go` where Thyme
  /// has an equivalent; the rest are the panel's own, for the WE9 author gate.
  func testThymesLayoutTakesThymesSizesWhereThymeHasThem() throws {
    let layout = try ThemeFixtures.loaded(ThemeFixtures.thymeFileContents()).theme.layout
    // `DividerWidth = 1.0`
    XCTAssertEqual(layout.dividerWidth, 1.0)
    // `PaddingLeft = 27.0` and `PaddingRight = 27.0`
    XCTAssertEqual(layout.paddingHorizontal, 27.0)
    // `PaddingVertical = 30.0`
    XCTAssertEqual(layout.paddingVertical, 30.0)
    // `TimeColumnToDivider = 25.0`, a horizontal gap in Thyme, used vertically
    XCTAssertEqual(layout.queryToDivider, 25.0)
    // `DividerToZones = 26.0`
    XCTAssertEqual(layout.dividerToList, 26.0)
    // Chosen: title_to_context_baseline plus Thyme's `ZoneRowPitch = 26.5`,
    // and 14 more by eye, so rows stand clearly apart (T37).
    XCTAssertEqual(layout.titleToContextBaseline, 20.0)
    XCTAssertEqual(layout.rowPitch, 20.0 + 26.5 + 14.0)
    // Chosen: `PanelCornerRadius = 6.5`, since Thyme draws no selection
    XCTAssertEqual(layout.selectionCornerRadius, 6.5)
    // Chosen, with no equivalent in Thyme.
    XCTAssertEqual(layout.panelWidth, 640)
    XCTAssertEqual(layout.iconSize, 16)
    XCTAssertEqual(layout.iconToText, 10)
    XCTAssertEqual(layout.selectionInset, 8)
    XCTAssertEqual(layout.visibleRows, 5)
  }

  func testEveryBuiltInFileCarriesItsBuiltInName() throws {
    for builtInTheme in BuiltInTheme.allCases {
      let fileContents = try ThemeFixtures.fileContents(named: builtInTheme.fileName)
      XCTAssertEqual(try ThemeFixtures.loaded(fileContents).theme.name, builtInTheme.name)
    }
    XCTAssertEqual(BuiltInTheme.allCases.map(\.name), ["Thyme", "System"])
  }

  func testSystemUsesThePlatformsOwnValuesAndNoGlow() throws {
    let theme = try ThemeFixtures.loaded(ThemeFixtures.systemFileContents()).theme
    for colour in [
      theme.panelFill, theme.primaryText, theme.secondaryText, theme.dimText,
      theme.dividerColour, theme.selectionFill, theme.selectionText, theme.outline.colour,
      theme.glow.colour,
    ] {
      XCTAssertEqual(colour, .system)
    }
    XCTAssertEqual(theme.outline.width, .system)
    XCTAssertEqual(theme.cornerRadius, .system)
    XCTAssertEqual(theme.fonts.family, .system)
    XCTAssertEqual(theme.fonts.querySize, .system)
    XCTAssertEqual(theme.fonts.titleSize, .system)
    XCTAssertEqual(theme.fonts.detailSize, .system)
    XCTAssertFalse(theme.glow.isDrawn)
  }

  func testEveryBuiltInThemeFileIsNamedOnce() {
    XCTAssertEqual(BuiltInTheme.allCases.map(\.fileName), ["thyme.json", "system.json"])
    XCTAssertEqual(BuiltInTheme.defaultTheme, .thyme)
  }

  // MARK: Unknown fields

  func testAnUnknownTokenIsRefusedNamingIt() throws {
    let fileContents = try ThemeFixtures.thymeFileContents(
      replacingToken: "shadow_colour", with: "#000000")
    let refusal = try XCTUnwrap(ThemeFixtures.refusal(for: fileContents))
    XCTAssertEqual(refusal.category, .unknownField)
    XCTAssertEqual(refusal.field, "tokens.shadow_colour")
    XCTAssertTrue(refusal.description.contains("tokens.shadow_colour"), refusal.description)
  }

  func testAnUnknownTopLevelFieldIsRefusedNamingIt() throws {
    var document = try ThemeFixtures.thymeDocument()
    document["author"] = "someone"
    let refusal = try XCTUnwrap(ThemeFixtures.refusal(for: ThemeFixtures.encoded(document)))
    XCTAssertEqual(refusal.category, .unknownField)
    XCTAssertEqual(refusal.field, "author")
  }

  func testANoteForAnUnknownTokenIsRefusedNamingIt() throws {
    var document = try ThemeFixtures.thymeDocument()
    var notes = try XCTUnwrap(document["notes"] as? [String: Any])
    notes["shadow_colour"] = "From nowhere"
    document["notes"] = notes
    let refusal = try XCTUnwrap(ThemeFixtures.refusal(for: ThemeFixtures.encoded(document)))
    XCTAssertEqual(refusal.category, .unknownField)
    XCTAssertEqual(refusal.field, "notes.shadow_colour")
  }

  func testANameWrittenWithAnEscapeIsNotAKnownName() throws {
    let thymeText = try XCTUnwrap(String(bytes: ThemeFixtures.thymeFileContents(), encoding: .utf8))
    let escapedText = thymeText.replacingOccurrences(
      of: "\"dim_text\": \"#d583d7\"", with: "\"dim\\u005ftext\": \"#d583d7\"")
    XCTAssertNotEqual(escapedText, thymeText)
    let refusal = try XCTUnwrap(ThemeFixtures.refusal(for: Data(escapedText.utf8)))
    XCTAssertEqual(refusal.category, .unknownField)
  }

  // MARK: Duplicate fields

  func testADuplicateTokenIsRefusedNamingIt() throws {
    let thymeText = try XCTUnwrap(String(bytes: ThemeFixtures.thymeFileContents(), encoding: .utf8))
    let duplicatedText = thymeText.replacingOccurrences(
      of: "\"dim_text\": \"#d583d7\",",
      with: "\"dim_text\": \"#d583d7\",\n    \"dim_text\": \"#000000\",")
    XCTAssertNotEqual(duplicatedText, thymeText)
    let refusal = try XCTUnwrap(ThemeFixtures.refusal(for: Data(duplicatedText.utf8)))
    XCTAssertEqual(refusal.category, .duplicateField)
    XCTAssertEqual(refusal.field, "tokens.dim_text")
  }

  func testADuplicateTopLevelFieldIsRefusedNamingIt() throws {
    let thymeText = try XCTUnwrap(String(bytes: ThemeFixtures.thymeFileContents(), encoding: .utf8))
    let duplicatedText = thymeText.replacingOccurrences(
      of: "\"name\": \"Thyme\",", with: "\"name\": \"Thyme\",\n  \"name\": \"Other\",")
    let refusal = try XCTUnwrap(ThemeFixtures.refusal(for: Data(duplicatedText.utf8)))
    XCTAssertEqual(refusal.category, .duplicateField)
    XCTAssertEqual(refusal.field, "name")
  }

  func testTheSameNameInDifferentObjectsIsNotADuplicate() throws {
    // Thyme's notes repeat every token name, each in its own object.
    XCTAssertNoThrow(try ThemeFixtures.loaded(ThemeFixtures.thymeFileContents()))
  }

  // MARK: Missing fields

  func testAMissingTokenIsRefusedNamingIt() throws {
    let fileContents = try ThemeFixtures.thymeFileContents(removingToken: "dim_text")
    let refusal = try XCTUnwrap(ThemeFixtures.refusal(for: fileContents))
    XCTAssertEqual(refusal.category, .missingField)
    XCTAssertEqual(refusal.field, "tokens.dim_text")
    XCTAssertTrue(refusal.description.contains("tokens.dim_text"), refusal.description)
  }

  func testEveryTokenIsRequired() throws {
    for tokenName in ThemeTokenName.allCases {
      let fileContents = try ThemeFixtures.thymeFileContents(removingToken: tokenName.rawValue)
      let refusal = try XCTUnwrap(ThemeFixtures.refusal(for: fileContents))
      XCTAssertEqual(refusal.category, .missingField, tokenName.rawValue)
      XCTAssertEqual(refusal.field, "tokens.\(tokenName.rawValue)")
    }
  }

  func testMissingTopLevelFieldsAreRefusedNamingThem() throws {
    for fieldName in ["format_version", "name", "tokens"] {
      var document = try ThemeFixtures.thymeDocument()
      document.removeValue(forKey: fieldName)
      let refusal = try XCTUnwrap(ThemeFixtures.refusal(for: ThemeFixtures.encoded(document)))
      XCTAssertEqual(refusal.category, .missingField, fieldName)
      XCTAssertEqual(refusal.field, fieldName)
    }
  }

  func testNotesAreOptional() throws {
    var document = try ThemeFixtures.thymeDocument()
    document.removeValue(forKey: "notes")
    XCTAssertNoThrow(try ThemeFixtures.loaded(ThemeFixtures.encoded(document)))
  }

  // MARK: Malformed values

  func testMalformedColoursAreRefusedNamingTheToken() throws {
    let malformedColours: [Any] = [
      "#d583d", "#d583d7f", "d583d7", "#gggggg", "violet", "System", "", 12, true, NSNull(),
    ]
    for malformedColour in malformedColours {
      let fileContents = try ThemeFixtures.thymeFileContents(
        replacingToken: "dim_text", with: malformedColour)
      let refusal = try XCTUnwrap(ThemeFixtures.refusal(for: fileContents))
      XCTAssertEqual(refusal.category, .malformedValue, "\(malformedColour)")
      XCTAssertEqual(refusal.field, "tokens.dim_text")
      XCTAssertTrue(refusal.description.contains("tokens.dim_text"), refusal.description)
    }
  }

  func testAColourInEitherCaseIsAccepted() throws {
    let fileContents = try ThemeFixtures.thymeFileContents(
      replacingToken: "dim_text", with: "#D583D7")
    let theme = try ThemeFixtures.loaded(fileContents).theme
    XCTAssertEqual(theme.dimText, .specified(ThemeColour(red: 0xd5, green: 0x83, blue: 0xd7)))
  }

  func testNumbersOutsideTheirBoundsAreRefusedNamingTheToken() throws {
    let outOfBounds: [(String, Double)] = [
      ("outline_width", 0.4), ("outline_width", 8.5),
      ("glow_passes", 0), ("glow_passes", 5), ("glow_radius", 0.5), ("glow_radius", 16.5),
      ("glow_strength", -0.1), ("glow_strength", 1.1),
      ("corner_radius", -0.5), ("corner_radius", 48.5),
      ("query_font_size", 5.5), ("title_font_size", 72.5), ("detail_font_size", 0),
    ]
    for (tokenName, value) in outOfBounds {
      let fileContents = try ThemeFixtures.thymeFileContents(replacingToken: tokenName, with: value)
      let refusal = try XCTUnwrap(ThemeFixtures.refusal(for: fileContents))
      XCTAssertEqual(refusal.category, .malformedValue, "\(tokenName) \(value)")
      XCTAssertEqual(refusal.field, "tokens.\(tokenName)")
    }
  }

  func testEveryNumberIsRefusedJustPastItsBounds() throws {
    for tokenName in ThemeTokenName.allCases {
      let pastBounds: [Double]
      switch tokenName.kind {
      case .number(let bounds, _):
        pastBounds = [bounds.lowerBound - 0.25, bounds.upperBound + 0.25]
      case .wholeNumber(let bounds):
        pastBounds = [Double(bounds.lowerBound - 1), Double(bounds.upperBound + 1)]
      case .colour, .fontFamily:
        continue
      }
      for value in pastBounds {
        let fileContents = try ThemeFixtures.thymeFileContents(
          replacingToken: tokenName.rawValue, with: value)
        let refusal = try XCTUnwrap(ThemeFixtures.refusal(for: fileContents))
        XCTAssertEqual(refusal.field, "tokens.\(tokenName.rawValue)", "\(value)")
      }
    }
  }

  func testAWholeNumberTokenRefusesAFraction() throws {
    for tokenName in ["glow_passes", "visible_rows"] {
      let fileContents = try ThemeFixtures.thymeFileContents(replacingToken: tokenName, with: 2.5)
      let refusal = try XCTUnwrap(ThemeFixtures.refusal(for: fileContents))
      XCTAssertEqual(refusal.category, .malformedValue, tokenName)
      XCTAssertEqual(refusal.field, "tokens.\(tokenName)")
    }
  }

  func testNumbersAtTheirBoundsAreAccepted() throws {
    for tokenName in ThemeTokenName.allCases {
      let atBounds: [Double]
      switch tokenName.kind {
      case .number(let bounds, _):
        atBounds = [bounds.lowerBound, bounds.upperBound]
      case .wholeNumber(let bounds):
        atBounds = [Double(bounds.lowerBound), Double(bounds.upperBound)]
      case .colour, .fontFamily:
        continue
      }
      for value in atBounds {
        let fileContents = try ThemeFixtures.thymeFileContents(
          replacingToken: tokenName.rawValue, with: value)
        XCTAssertNoThrow(
          try ThemeFixtures.loaded(fileContents), "\(tokenName.rawValue) \(value)")
      }
    }
  }

  func testNumbersWrittenAsTextOrBooleansAreRefused() throws {
    for value: Any in ["1.0", true, ["width": 1]] {
      let fileContents = try ThemeFixtures.thymeFileContents(
        replacingToken: "outline_width", with: value)
      let refusal = try XCTUnwrap(ThemeFixtures.refusal(for: fileContents))
      XCTAssertEqual(refusal.category, .malformedValue, "\(value)")
      XCTAssertEqual(refusal.field, "tokens.outline_width")
    }
  }

  func testSystemIsRefusedWhereThePlatformHasNoValue() throws {
    let numbersWithNoPlatformValue = ThemeTokenName.allCases.filter { tokenName in
      switch tokenName.kind {
      case .number(_, let acceptsSystem): return !acceptsSystem
      case .wholeNumber: return true
      case .colour, .fontFamily: return false
      }
    }.map(\.rawValue)
    XCTAssertTrue(numbersWithNoPlatformValue.contains("glow_strength"))
    XCTAssertTrue(numbersWithNoPlatformValue.contains("divider_width"))
    for tokenName in numbersWithNoPlatformValue {
      let fileContents = try ThemeFixtures.thymeFileContents(
        replacingToken: tokenName, with: "system")
      let refusal = try XCTUnwrap(ThemeFixtures.refusal(for: fileContents))
      XCTAssertEqual(refusal.category, .malformedValue, tokenName)
      XCTAssertEqual(refusal.field, "tokens.\(tokenName)")
    }
  }

  func testMalformedFontFamiliesAreRefused() throws {
    let malformedFamilies: [Any] = ["", String(repeating: "M", count: 129), "Jet\u{7}Brains", 3]
    for malformedFamily in malformedFamilies {
      let fileContents = try ThemeFixtures.thymeFileContents(
        replacingToken: "font_family", with: malformedFamily)
      let refusal = try XCTUnwrap(ThemeFixtures.refusal(for: fileContents))
      XCTAssertEqual(refusal.category, .malformedValue)
      XCTAssertEqual(refusal.field, "tokens.font_family")
    }
  }

  func testAFontFamilyAtItsBoundIsAccepted() throws {
    let fileContents = try ThemeFixtures.thymeFileContents(
      replacingToken: "font_family", with: String(repeating: "M", count: 128))
    XCTAssertNoThrow(try ThemeFixtures.loaded(fileContents))
  }

  func testMalformedNamesAreRefused() throws {
    for malformedName: Any in ["", String(repeating: "T", count: 65), "Thy\nme", 1] {
      var document = try ThemeFixtures.thymeDocument()
      document["name"] = malformedName
      let refusal = try XCTUnwrap(ThemeFixtures.refusal(for: ThemeFixtures.encoded(document)))
      XCTAssertEqual(refusal.category, .malformedValue)
      XCTAssertEqual(refusal.field, "name")
    }
  }

  func testMalformedNotesAreRefused() throws {
    for malformedNote: Any in ["", String(repeating: "n", count: 257), 4] {
      var document = try ThemeFixtures.thymeDocument()
      var notes = try XCTUnwrap(document["notes"] as? [String: Any])
      notes["dim_text"] = malformedNote
      document["notes"] = notes
      let refusal = try XCTUnwrap(ThemeFixtures.refusal(for: ThemeFixtures.encoded(document)))
      XCTAssertEqual(refusal.category, .malformedValue)
      XCTAssertEqual(refusal.field, "notes.dim_text")
    }
  }

  func testTokensAndNotesMustBeObjects() throws {
    for fieldName in ["tokens", "notes"] {
      var document = try ThemeFixtures.thymeDocument()
      document[fieldName] = ["panel_fill"]
      let refusal = try XCTUnwrap(ThemeFixtures.refusal(for: ThemeFixtures.encoded(document)))
      XCTAssertEqual(refusal.category, .malformedValue, fieldName)
      XCTAssertEqual(refusal.field, fieldName)
    }
  }

  func testAnotherFormatVersionIsRefused() throws {
    var document = try ThemeFixtures.thymeDocument()
    document["format_version"] = 2
    let refusal = try XCTUnwrap(ThemeFixtures.refusal(for: ThemeFixtures.encoded(document)))
    XCTAssertEqual(refusal.category, .unsupportedFormatVersion)
    XCTAssertEqual(refusal.field, "format_version")
  }

  /// A later version may add, drop or repeat fields; it is counted as a
  /// version mismatch whatever else is wrong with it by version 1's rules.
  func testTheVersionIsCheckedBeforeAnythingElse() throws {
    var withNewField = try ThemeFixtures.thymeDocument()
    withNewField["format_version"] = 2
    withNewField["palette"] = ["accent": "#ffffff"]
    var withoutTokens = try ThemeFixtures.thymeDocument()
    withoutTokens["format_version"] = 2
    withoutTokens.removeValue(forKey: "tokens")
    let thymeText = try XCTUnwrap(String(bytes: ThemeFixtures.thymeFileContents(), encoding: .utf8))
    let withDuplicate = thymeText.replacingOccurrences(
      of: "\"format_version\": 1,", with: "\"format_version\": 2,\n  \"name\": \"Again\",")
    XCTAssertNotEqual(withDuplicate, thymeText)
    for fileContents in [
      try ThemeFixtures.encoded(withNewField), try ThemeFixtures.encoded(withoutTokens),
      Data(withDuplicate.utf8),
    ] {
      let refusal = try XCTUnwrap(ThemeFixtures.refusal(for: fileContents))
      XCTAssertEqual(refusal.category, .unsupportedFormatVersion, refusal.description)
    }
  }

  /// Two copies of `format_version` disagree on the version, whichever comes
  /// first, so the file is refused as a duplicate, never read as either.
  func testARepeatedFormatVersionIsAlwaysADuplicate() throws {
    let copies = [
      ("2", "1"), ("1", "2"), ("1", "1"), ("2", "2"), ("\"x\"", "1"),
    ]
    for (first, second) in copies {
      let text = """
        {"format_version": \(first), "format_version": \(second), "name": "A", "tokens": {}}
        """
      let refusal = try XCTUnwrap(ThemeFixtures.refusal(for: Data(text.utf8)))
      XCTAssertEqual(refusal.reason, .duplicateField("format_version"), "\(first) \(second)")
    }
    let escaped = """
      {"name": "A", "format_version": 2, "format_versio\\u006e": 1, "tokens": {}}
      """
    let refusal = try XCTUnwrap(ThemeFixtures.refusal(for: Data(escaped.utf8)))
    XCTAssertEqual(refusal.reason, .duplicateField("format_version"))
  }

  func testALaterVersionWithAnotherDuplicateOrDeepNestingIsStillAVersionMismatch() throws {
    let deepNotes = String(repeating: "[", count: 20) + String(repeating: "]", count: 20)
    for text in [
      #"{"format_version": 2, "name": "A", "name": "B", "tokens": {}}"#,
      #"{"format_version": 2, "name": "A", "tokens": {}, "notes": \#(deepNotes)}"#,
    ] {
      let refusal = try XCTUnwrap(ThemeFixtures.refusal(for: Data(text.utf8)))
      XCTAssertEqual(refusal.category, .unsupportedFormatVersion, text)
    }
  }

  func testAVersionRefusalNeverRepeatsTheVersion() throws {
    var document = try ThemeFixtures.thymeDocument()
    document["format_version"] = 987_654_321
    let refusal = try XCTUnwrap(ThemeFixtures.refusal(for: ThemeFixtures.encoded(document)))
    XCTAssertEqual(refusal.reason, .unsupportedFormatVersion)
    XCTAssertFalse(refusal.description.contains("987654321"), refusal.description)
  }

  func testAFormatVersionThatIsNotAWholeNumberIsRefused() throws {
    for malformedVersion: Any in ["1", 1.5, true] {
      var document = try ThemeFixtures.thymeDocument()
      document["format_version"] = malformedVersion
      let refusal = try XCTUnwrap(ThemeFixtures.refusal(for: ThemeFixtures.encoded(document)))
      XCTAssertEqual(refusal.category, .malformedValue, "\(malformedVersion)")
      XCTAssertEqual(refusal.field, "format_version")
    }
  }

  // MARK: The file as a whole

  func testTextThatIsNotAJSONObjectIsRefused() throws {
    for text in ["", "{", "[]", "\"Thyme\"", "{\"name\": }", "{} {}"] {
      let refusal = try XCTUnwrap(ThemeFixtures.refusal(for: Data(text.utf8)))
      XCTAssertEqual(refusal.category, .malformedDocument, text)
      XCTAssertNil(refusal.field)
    }
  }

  func testAFileOverTheBoundIsRefusedBeforeItIsParsed() throws {
    // Not JSON at all, so only a size check made before parsing can name the size.
    let oversized = Data(repeating: UInt8(ascii: "x"), count: ThemeLoader.maximumFileBytes + 1)
    let refusal = try XCTUnwrap(ThemeFixtures.refusal(for: oversized))
    XCTAssertEqual(refusal.category, .fileTooLarge)
    XCTAssertTrue(
      refusal.description.contains(String(ThemeLoader.maximumFileBytes)), refusal.description)
  }

  func testAFileExactlyAtTheBoundIsRead() throws {
    var fileContents = try ThemeFixtures.thymeFileContents()
    let padding = ThemeLoader.maximumFileBytes - fileContents.count
    guard padding > 0 else {
      return XCTFail("Thyme's file is already \(fileContents.count) bytes")
    }
    fileContents.append(Data(repeating: UInt8(ascii: " "), count: padding))
    XCTAssertEqual(fileContents.count, ThemeLoader.maximumFileBytes)
    XCTAssertNoThrow(try ThemeFixtures.loaded(fileContents))
  }

  // MARK: Encoding

  func testOnlyUTF8IsRead() throws {
    let thymeText = try XCTUnwrap(String(bytes: ThemeFixtures.thymeFileContents(), encoding: .utf8))
    for encoding in [String.Encoding.utf16LittleEndian, .utf16BigEndian, .utf16, .utf32] {
      let fileContents = try XCTUnwrap(thymeText.data(using: encoding))
      let refusal = try XCTUnwrap(ThemeFixtures.refusal(for: fileContents))
      XCTAssertEqual(refusal.category, .malformedDocument, String(describing: encoding))
    }
  }

  func testAUTF8ByteOrderMarkIsRefused() throws {
    let fileContents = Data([0xEF, 0xBB, 0xBF]) + (try ThemeFixtures.thymeFileContents())
    let refusal = try XCTUnwrap(ThemeFixtures.refusal(for: fileContents))
    XCTAssertEqual(refusal.category, .malformedDocument)
  }

  func testInvalidUTF8IsRefusedAsMalformed() throws {
    var fileContents = try ThemeFixtures.thymeFileContents()
    fileContents.append(0xFF)
    XCTAssertEqual(
      try XCTUnwrap(ThemeFixtures.refusal(for: fileContents)).category, .malformedDocument)
  }

  // MARK: Visible text

  func testNamesAndFamiliesOfWhiteSpaceAloneAreRefused() throws {
    for blank in [" ", "   ", "\u{00A0}", "\u{3000}\u{2003}"] {
      var document = try ThemeFixtures.thymeDocument()
      document["name"] = blank
      let nameRefusal = try XCTUnwrap(ThemeFixtures.refusal(for: ThemeFixtures.encoded(document)))
      XCTAssertEqual(nameRefusal.field, "name")
      let familyRefusal = try XCTUnwrap(
        ThemeFixtures.refusal(
          for: ThemeFixtures.thymeFileContents(replacingToken: "font_family", with: blank)))
      XCTAssertEqual(familyRefusal.field, "tokens.font_family")
    }
  }

  func testInvisibleAndBidirectionalCharactersAreRefused() throws {
    let invisibles = [
      "\u{202E}", "\u{200E}", "\u{2066}", "\u{061C}", "\u{200B}", "\u{200D}", "\u{2060}",
      "\u{2028}", "\u{2029}", "\u{FEFF}", "\u{00AD}", "\u{0085}",
    ]
    for invisible in invisibles {
      var document = try ThemeFixtures.thymeDocument()
      document["name"] = "Vio\(invisible)let"
      let refusal = try XCTUnwrap(ThemeFixtures.refusal(for: ThemeFixtures.encoded(document)))
      XCTAssertEqual(refusal.field, "name", invisible.debugDescription)
    }
  }

  func testInvisibleCharactersBeyondTheBasicPlaneAreRefused() throws {
    let invisibles: [UInt32] = [
      0xFE00, 0xFE0F, 0x2800, 0xE0001, 0xE0020, 0xE007F, 0xE0100, 0xE01EF, 0xE0FFF, 0x1D173,
      0x1D17A, 0x1BCA0, 0x1BCA3, 0x13430, 0x1345F, 0x110BD,
    ]
    for value in invisibles {
      var document = try ThemeFixtures.thymeDocument()
      document["name"] = "Vio\(Character(try XCTUnwrap(Unicode.Scalar(value))))let"
      let refusal = try XCTUnwrap(ThemeFixtures.refusal(for: ThemeFixtures.encoded(document)))
      XCTAssertEqual(refusal.field, "name", String(format: "U+%04X", value))
    }
  }

  func testOrdinaryNamesWithSpacesAndAccentsLoad() throws {
    for name in ["Thyme Light", "Café Noir", "\u{1F33F} Herb", "Mono\u{00A0}Night"] {
      var document = try ThemeFixtures.thymeDocument()
      document["name"] = name
      XCTAssertNoThrow(try ThemeFixtures.loaded(ThemeFixtures.encoded(document)), name)
    }
  }

  // MARK: User themes

  func testAUserThemeMayNotTakeABuiltInName() throws {
    for name in ["Thyme", "System", "thyme", "SYSTEM", " Thyme "] {
      var document = try ThemeFixtures.thymeDocument()
      document["name"] = name
      let result = ThemeLoader.loadUserTheme(fileContents: try ThemeFixtures.encoded(document))
      guard case .failure(let refusal) = result else {
        XCTFail("\(name) loaded as a user theme")
        continue
      }
      XCTAssertEqual(refusal.category, .builtInName, name)
      XCTAssertEqual(refusal.field, "name")
      XCTAssertFalse(refusal.description.contains(name.trimmingCharacters(in: .whitespaces)))
    }
  }

  private func userThemeRefusal(named name: String) throws -> ThemeRefusal? {
    var document = try ThemeFixtures.thymeDocument()
    document["name"] = name
    guard
      case .failure(let refusal) = ThemeLoader.loadUserTheme(
        fileContents: try ThemeFixtures.encoded(document))
    else {
      return nil
    }
    return refusal
  }

  /// UTS 39 skeletons: letters from other scripts, small capitals,
  /// mathematical and full width letters, and inner spaces.
  func testABuiltInNameSpelledWithLookAlikesIsRefused() throws {
    let lookAlikes = [
      "\u{0422}hyme", "S\u{0443}stem", "\u{03A4}hyme", "\u{1D1B}\u{029C}\u{028F}\u{1D0D}\u{1D07}",
      "\u{1D413}\u{1D421}\u{1D432}\u{1D426}\u{1D41E}", "\u{FF34}hyme", "Thy me", "S y s t e m",
      "Thyrne", "\u{FF34}\u{FF48}\u{FF59}\u{FF4D}\u{FF45}", "\u{0405}\u{0443}\u{0455}t\u{0435}m",
      "THYME",
      "\u{0422}\u{041D}\u{03A5}\u{041C}\u{0415}",
    ]
    for name in lookAlikes {
      let refusal = try userThemeRefusal(named: name)
      XCTAssertEqual(refusal?.category, .builtInName, name.debugDescription)
    }
  }

  /// UTS 39 maps some letters to small capitals it leaves unmapped
  /// themselves, which the table adds; those letters reach the built in
  /// names' letters through them.
  func testLettersMappedToTheAddedSmallCapitalsAreRefused() throws {
    let lookAlikes = [
      "Sys\u{0442}em", "\u{03C4}hyme", "T\u{043D}yme",
      "\u{0455}\u{0443}\u{0455}\u{0442}\u{0435}\u{1D0D}",
      "\u{1D1B}\u{029C}\u{028F}\u{1D0D}\u{1D07}",
    ]
    for name in lookAlikes {
      let refusal = try userThemeRefusal(named: name)
      XCTAssertEqual(refusal?.category, .builtInName, name.debugDescription)
    }
  }

  func testNamesThatOnlyContainABuiltInNameLoad() throws {
    for name in ["Thyme Dark", "Thymes", "Systems", "My System", "Thyne", "Sistem"] {
      XCTAssertNil(try userThemeRefusal(named: name), name)
    }
  }

  func testAUserThemeWithItsOwnNameLoads() throws {
    let loadedTheme = try ThemeLoader.loadUserTheme(
      fileContents: ThemeFixtures.userThemeFileContents()
    ).get()
    XCTAssertEqual(loadedTheme.theme.name, ThemeFixtures.userThemeName)
  }

  func testAUserThemeFileIsReadByURL() throws {
    let fileURL = try temporaryFile(ThemeFixtures.userThemeFileContents())
    let loadedTheme = try ThemeLoader.loadUserTheme(at: fileURL).get()
    XCTAssertEqual(loadedTheme.theme.name, ThemeFixtures.userThemeName)
  }

  /// Loads on another thread, so a read that blocks for ever, as one of a
  /// pipe no one writes to does, fails the test instead of hanging the run.
  private func loadUserThemePromptly(at fileURL: URL, releasing fifoURL: URL?) -> ThemeRefusal? {
    let finished = DispatchSemaphore(value: 0)
    let outcome = OutcomeBox()
    DispatchQueue.global().async {
      outcome.store(ThemeLoader.loadUserTheme(at: fileURL))
      finished.signal()
    }
    guard finished.wait(timeout: .now() + themeLoadBackstop) == .success else {
      if let fifoURL {
        // Opening and closing the write end releases a reader blocked in open.
        let writeEnd = open(fifoURL.path, O_WRONLY | O_NONBLOCK)
        if writeEnd >= 0 { close(writeEnd) }
      }
      XCTFail("loading \(fileURL.lastPathComponent) never ended")
      return nil
    }
    guard case .failure(let refusal) = outcome.result else {
      XCTFail("\(fileURL.lastPathComponent) loaded")
      return nil
    }
    return refusal
  }

  private final class OutcomeBox: @unchecked Sendable {
    private let lock = NSLock()
    private var stored: Result<LoadedTheme, ThemeRefusal>?

    func store(_ result: Result<LoadedTheme, ThemeRefusal>) {
      lock.withLock { stored = result }
    }

    var result: Result<LoadedTheme, ThemeRefusal>? {
      lock.withLock { stored }
    }
  }

  func testAFifoWithNoWriterIsRefusedAsUnreadable() throws {
    let fifoURL = FileManager.default.temporaryDirectory.appendingPathComponent(
      "tfii-theme-\(UUID().uuidString).json")
    XCTAssertEqual(mkfifo(fifoURL.path, 0o600), 0)
    addTeardownBlock { try? FileManager.default.removeItem(at: fifoURL) }
    let refusal = loadUserThemePromptly(at: fifoURL, releasing: fifoURL)
    XCTAssertEqual(refusal?.category, .unreadableFile)
  }

  func testAFifoBehindASymbolicLinkIsRefusedAsUnreadable() throws {
    let fifoURL = FileManager.default.temporaryDirectory.appendingPathComponent(
      "tfii-theme-\(UUID().uuidString)")
    XCTAssertEqual(mkfifo(fifoURL.path, 0o600), 0)
    let linkURL = fifoURL.appendingPathExtension("json")
    try FileManager.default.createSymbolicLink(at: linkURL, withDestinationURL: fifoURL)
    addTeardownBlock {
      try? FileManager.default.removeItem(at: linkURL)
      try? FileManager.default.removeItem(at: fifoURL)
    }
    let refusal = loadUserThemePromptly(at: linkURL, releasing: fifoURL)
    XCTAssertEqual(refusal?.category, .unreadableFile)
  }

  func testAnythingButARegularFileIsRefusedAsUnreadable() {
    for path in ["/dev/null", "/dev/zero", NSTemporaryDirectory()] {
      let refusal = loadUserThemePromptly(at: URL(fileURLWithPath: path), releasing: nil)
      XCTAssertEqual(refusal?.category, .unreadableFile, path)
    }
  }

  func testARegularFileBehindASymbolicLinkLoads() throws {
    let fileURL = try temporaryFile(ThemeFixtures.userThemeFileContents())
    let linkURL = fileURL.appendingPathExtension("link")
    try FileManager.default.createSymbolicLink(at: linkURL, withDestinationURL: fileURL)
    addTeardownBlock { try? FileManager.default.removeItem(at: linkURL) }
    XCTAssertNoThrow(try ThemeLoader.loadUserTheme(at: linkURL).get())
  }

  /// A sparse file of a gigabyte: refused having read one byte past the
  /// bound, never copied whole.
  func testAHugeFileIsRefusedAfterReadingOneBytePastTheBound() throws {
    let fileURL = try temporaryFile(Data())
    let sparseFile = try FileHandle(forWritingTo: fileURL)
    try sparseFile.truncate(atOffset: 1 << 30)
    try sparseFile.close()
    let result = ThemeLoader.loadUserTheme(at: fileURL)
    guard case .failure(let refusal) = result else {
      return XCTFail("a gigabyte file loaded")
    }
    XCTAssertEqual(refusal.reason, .fileTooLarge(byteCount: ThemeLoader.maximumFileBytes + 1))
  }

  func testAFileThatCannotBeReadIsRefused() throws {
    let missingURL = FileManager.default.temporaryDirectory.appendingPathComponent(
      "tfii-theme-\(UUID().uuidString).json")
    guard case .failure(let refusal) = ThemeLoader.loadUserTheme(at: missingURL) else {
      return XCTFail("a missing file loaded")
    }
    XCTAssertEqual(refusal.category, .unreadableFile)
    XCTAssertNil(refusal.field)
    XCTAssertFalse(refusal.description.contains(missingURL.lastPathComponent))
  }

  private func temporaryFile(_ fileContents: Data) throws -> URL {
    let fileURL = FileManager.default.temporaryDirectory.appendingPathComponent(
      "tfii-theme-\(UUID().uuidString).json")
    try fileContents.write(to: fileURL)
    addTeardownBlock {
      try? FileManager.default.removeItem(at: fileURL)
    }
    return fileURL
  }

  func testEveryRefusalCategoryHasADistinctName() {
    let names = ThemeRefusalCategory.allCases.map(\.rawValue)
    XCTAssertEqual(Set(names).count, names.count)
  }
}
