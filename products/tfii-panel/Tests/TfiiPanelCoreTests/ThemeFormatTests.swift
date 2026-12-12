import Foundation
import TfiiPanelCore
import XCTest

/// The theme format is written three times: the schema, which the Windows
/// panel reads, the loader's token table, and the README. These tests keep
/// the second and third in step with the first (datum 0.7).
final class ThemeFormatTests: XCTestCase {
  private func schema() throws -> [String: Any] {
    let schemaURL = ThemeFixtures.sharedThemeDirectory.appendingPathComponent(
      "tfii-theme.schema.json")
    let parsed = try JSONSerialization.jsonObject(with: Data(contentsOf: schemaURL))
    return try XCTUnwrap(parsed as? [String: Any])
  }

  private func dictionary(_ value: Any?) throws -> [String: Any] {
    try XCTUnwrap(value as? [String: Any])
  }

  /// A schema property, following one `$ref` into `$defs`.
  private func resolved(_ property: [String: Any], in schema: [String: Any]) throws -> [String:
    Any]
  {
    guard let reference = property["$ref"] as? String else {
      return property
    }
    let definitionName = try XCTUnwrap(reference.split(separator: "/").last)
    return try dictionary(dictionary(schema["$defs"])[String(definitionName)])
  }

  private func tokenProperties() throws -> [String: Any] {
    let schema = try schema()
    let properties = try dictionary(schema["properties"])
    return try dictionary(dictionary(properties["tokens"])["properties"])
  }

  func testTheSchemaNamesEveryTokenAndNoOther() throws {
    let schema = try schema()
    let properties = try dictionary(schema["properties"])
    let tokens = try dictionary(properties["tokens"])
    let expected = ThemeTokenName.allCases.map(\.rawValue)
    XCTAssertEqual(try tokenProperties().keys.sorted(), expected.sorted())
    XCTAssertEqual(tokens["required"] as? [String], expected)
    let tokenNameEnumeration = try dictionary(dictionary(schema["$defs"])["token_name"])["enum"]
    XCTAssertEqual(tokenNameEnumeration as? [String], expected)
  }

  func testTheSchemaStatesEachTokensKindAndBounds() throws {
    let schema = try schema()
    let properties = try tokenProperties()
    for tokenName in ThemeTokenName.allCases {
      let property = try resolved(dictionary(properties[tokenName.rawValue]), in: schema)
      let alternatives = (property["oneOf"] as? [[String: Any]]) ?? [property]
      let acceptsSystem = alternatives.contains { alternative in
        alternative["const"] as? String == "system"
      }
      let concrete = try XCTUnwrap(
        alternatives.first { alternative in alternative["const"] == nil }, tokenName.rawValue)
      switch tokenName.kind {
      case .colour:
        XCTAssertTrue(acceptsSystem, tokenName.rawValue)
        XCTAssertEqual(concrete["pattern"] as? String, "^#[0-9A-Fa-f]{6}$", tokenName.rawValue)
      case .fontFamily:
        XCTAssertTrue(acceptsSystem, tokenName.rawValue)
        XCTAssertEqual(concrete["$ref"] as? String, "#/$defs/visible_text")
        XCTAssertEqual(concrete["maxLength"] as? Int, Theme.maximumFontFamilyCharacters)
      case .wholeNumber(let bounds):
        XCTAssertFalse(acceptsSystem, tokenName.rawValue)
        XCTAssertEqual(concrete["type"] as? String, "integer", tokenName.rawValue)
        XCTAssertEqual(concrete["minimum"] as? Int, bounds.lowerBound, tokenName.rawValue)
        XCTAssertEqual(concrete["maximum"] as? Int, bounds.upperBound, tokenName.rawValue)
      case .number(let bounds, let tokenAcceptsSystem):
        XCTAssertEqual(acceptsSystem, tokenAcceptsSystem, tokenName.rawValue)
        XCTAssertEqual(concrete["type"] as? String, "number", tokenName.rawValue)
        XCTAssertEqual(concrete["minimum"] as? Double, bounds.lowerBound, tokenName.rawValue)
        XCTAssertEqual(concrete["maximum"] as? Double, bounds.upperBound, tokenName.rawValue)
      }
    }
  }

  func testTheSchemaStatesTheLoadersOtherBounds() throws {
    let schema = try schema()
    XCTAssertEqual(schema["x-tfii-max-file-bytes"] as? Int, ThemeLoader.maximumFileBytes)
    let properties = try dictionary(schema["properties"])
    XCTAssertEqual(
      try dictionary(properties["format_version"])["const"] as? Int,
      ThemeLoader.supportedFormatVersion)
    let name = try dictionary(properties["name"])
    XCTAssertEqual(name["$ref"] as? String, "#/$defs/visible_text")
    XCTAssertEqual(name["maxLength"] as? Int, Theme.maximumNameCharacters)
    let notes = try dictionary(properties["notes"])
    let note = try dictionary(notes["additionalProperties"])
    XCTAssertEqual(note["$ref"] as? String, "#/$defs/visible_text")
    XCTAssertEqual(note["maxLength"] as? Int, Theme.maximumNoteCharacters)
  }

  // MARK: The one rule for visible text

  private func visibleTextExpression() throws -> NSRegularExpression {
    let visibleText = try dictionary(dictionary(schema()["$defs"])["visible_text"])
    XCTAssertEqual(visibleText["minLength"] as? Int, 1)
    return try NSRegularExpression(pattern: XCTUnwrap(visibleText["pattern"] as? String))
  }

  /// The scalars the rule must decide on: the whole basic plane, the whole
  /// supplementary plane of symbols and scripts, where the musical,
  /// shorthand and Egyptian format controls are, and the tags and variation
  /// selectors plane up to its last assigned block; the other planes hold no
  /// format character.
  private static let scalarsToCompare: [UInt32] =
    Array(0x0000...0xFFFD) + Array(0x1_0000...0x1_FFFF) + Array(0xE_0000...0xE_0FFF)
    + [0x10_FFFD]

  private static func nameDocument(_ escapedName: String) -> Data {
    Data(
      """
      {"format_version": 1, "name": "\(escapedName)", "tokens": {}}
      """.utf8)
  }

  /// Whether the loader passes `name` by the name rule: the file still fails
  /// for its empty tokens, which is checked after the name.
  private static func loaderAcceptsName(_ escapedName: String) -> Bool {
    guard case .failure(let refusal) = ThemeLoader.load(fileContents: nameDocument(escapedName))
    else {
      return true
    }
    return refusal.field != "name"
  }

  private static func escaped(_ value: UInt32) -> String {
    if value <= 0xFFFF {
      return String(format: "\\u%04x", value)
    }
    return String(Character(Unicode.Scalar(value)!))
  }

  private static func schemaAccepts(_ text: String, _ expression: NSRegularExpression) -> Bool {
    expression.firstMatch(in: text, range: NSRange(text.startIndex..., in: text)) != nil
  }

  func testTheLoaderAndTheSchemaAgreeOnEveryScalarBetweenOtherText() throws {
    let expression = try visibleTextExpression()
    var disagreements: [String] = []
    for value in Self.scalarsToCompare {
      guard let scalar = Unicode.Scalar(value) else { continue }
      let schemaVerdict = Self.schemaAccepts("A\(Character(scalar))B", expression)
      let loaderVerdict = Self.loaderAcceptsName("A\(Self.escaped(value))B")
      if schemaVerdict != loaderVerdict {
        disagreements.append(String(format: "U+%04X", value))
      }
    }
    XCTAssertEqual(disagreements, [], disagreements.joined(separator: " "))
  }

  func testTheLoaderAndTheSchemaAgreeOnEveryScalarAlone() throws {
    let expression = try visibleTextExpression()
    var disagreements: [String] = []
    for value in Self.scalarsToCompare {
      guard let scalar = Unicode.Scalar(value) else { continue }
      let schemaVerdict = Self.schemaAccepts(String(Character(scalar)), expression)
      let loaderVerdict = Self.loaderAcceptsName(Self.escaped(value))
      if schemaVerdict != loaderVerdict {
        disagreements.append(String(format: "U+%04X", value))
      }
    }
    XCTAssertEqual(disagreements, [], disagreements.joined(separator: " "))
  }

  /// The rule rests on general categories: every control, format character
  /// and line or paragraph separator in all of Unicode, by this toolchain's
  /// tables, is refused, so a format character added to Unicode fails here
  /// until the rule names it.
  func testTheRuleRefusesEveryControlFormatAndSeparatorScalar() throws {
    let expression = try visibleTextExpression()
    var accepted: [String] = []
    for value in UInt32(0)...0x10_FFFF {
      guard let scalar = Unicode.Scalar(value) else { continue }
      switch scalar.properties.generalCategory {
      case .control, .format, .lineSeparator, .paragraphSeparator:
        if Self.schemaAccepts("A\(Character(scalar))B", expression) {
          accepted.append(String(format: "U+%04X", value))
        }
      default:
        continue
      }
    }
    XCTAssertEqual(accepted, [], accepted.joined(separator: " "))
  }

  func testTheRuleRefusesWhatItIsMeantTo() throws {
    let expression = try visibleTextExpression()
    for refused in [
      "\u{0}", "A\u{1F}B", "A\u{7F}B", "A\u{85}B", "A\u{202E}B", "A\u{200B}B", "A\u{2028}B",
      "A\u{FEFF}B", " ", "\u{3000}", "A\u{FE0F}B", "A\u{E0020}B", "A\u{1D173}B", "A\u{2800}B",
      "A\u{13430}B", "A\u{1BCA0}B", "A\u{E0100}B",
    ] {
      XCTAssertFalse(Self.schemaAccepts(refused, expression), refused.debugDescription)
    }
    for accepted in ["Thyme", "Café Noir", " Thyme", "\u{1F33F}"] {
      XCTAssertTrue(Self.schemaAccepts(accepted, expression), accepted)
    }
  }

  // MARK: The built in name table

  /// `shared/theme/name-confusables.json` is the table the Windows panel
  /// reads; the loader carries the same mappings until the package bundles
  /// the shared files.
  func testTheLoadersNameTableIsTheSharedOne() throws {
    let tableURL = ThemeFixtures.sharedThemeDirectory.appendingPathComponent(
      "name-confusables.json")
    let table = try dictionary(JSONSerialization.jsonObject(with: Data(contentsOf: tableURL)))
    let rows = try XCTUnwrap(table["mappings"] as? [[String]])
    var shared: [UInt32: [UInt32]] = [:]
    for row in rows {
      let values = try row.map { hexadecimal in try XCTUnwrap(UInt32(hexadecimal, radix: 16)) }
      XCTAssertNil(shared[values[0]], row[0])
      shared[values[0]] = Array(values.dropFirst())
    }
    XCTAssertEqual(shared, ThemeNameSkeleton.mappings)
    XCTAssertGreaterThan(shared.count, 300)
    XCTAssertLessThanOrEqual(shared.count, ThemeNameSkeleton.maximumMappings)
    let prototypes = Set(shared.values.joined())
    let sources = Set(shared.keys)
    XCTAssertTrue(
      prototypes.isDisjoint(with: sources),
      "every prototype must be final, so one pass of the table is enough")
  }

  func testTheReadmeDefinesTheGlowAsThymeDrawsIt() throws {
    let readmeURL = ThemeFixtures.sharedThemeDirectory.appendingPathComponent("README.md")
    let readme = try String(contentsOf: readmeURL, encoding: .utf8)
    for phrase in [
      "`glow_passes` box blurs", "2 × `glow_radius` + 1", "peak alpha",
      "`glow_passes` × `glow_radius`",
    ] {
      XCTAssertTrue(readme.contains(phrase), phrase)
    }
  }

  func testTheReadmesTokenTableNamesEveryTokenInOrder() throws {
    let readmeURL = ThemeFixtures.sharedThemeDirectory.appendingPathComponent("README.md")
    let readme = try String(contentsOf: readmeURL, encoding: .utf8)
    let tokensSection = try XCTUnwrap(
      readme.components(separatedBy: "\n## Tokens\n").dropFirst().first?
        .components(separatedBy: "\n## ").first)
    let tableNames = tokensSection.split(separator: "\n").compactMap { line -> String? in
      guard line.hasPrefix("| `") else {
        return nil
      }
      return line.split(separator: "`").dropFirst().first.map(String.init)
    }
    XCTAssertEqual(tableNames, ThemeTokenName.allCases.map(\.rawValue))
  }

  func testTheReadmeListsEveryContrastPair() throws {
    let readmeURL = ThemeFixtures.sharedThemeDirectory.appendingPathComponent("README.md")
    let readme = try String(contentsOf: readmeURL, encoding: .utf8)
    for pair in ThemeContrast.pairs {
      XCTAssertTrue(
        readme.contains("| `\(pair.foreground.rawValue)` | `\(pair.background.rawValue)` |"),
        "\(pair.foreground.rawValue) on \(pair.background.rawValue)")
    }
  }
}
