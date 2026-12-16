import Foundation
import XCTest

@testable import TfiiPanelCore
@testable import TfiiPanelModel

/// Provider text is shown by the one rule the command line and the macOS
/// provider use, `shared/rust/tfii-displayable-text` (F1), which the panel
/// calls through the C ABI of `tfii-drawn-panel-ffi` (T29), so no copy of
/// it or its Unicode tables is kept here. These tests run the cases file the
/// crate and the provider also run, through the panel's own path, and check
/// what the panel builds on the rule.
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

  /// Whether the rule may remove `scalar` in some text: exactly when it goes
  /// after an ASCII letter, which nothing joins and no selector modifies, as
  /// the crate's test of `may_be_removed` checks over the whole of Unicode.
  private static func mayBeRemoved(_ scalar: Unicode.Scalar) -> Bool {
    ProviderText.displayable("a\(scalar)") == "a"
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
    var uncovered: [String] = []
    for value in UInt32(0)...0x10_FFFF {
      guard let scalar = Unicode.Scalar(value), scalar.properties.generalCategory == .format
      else { continue }
      let visibleMark = visibleMarks.contains { range in range.contains(value) }
      if !Self.mayBeRemoved(scalar) && !visibleMark {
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
    var accepted: [String] = []
    for value in UInt32(0)...0x10_FFFF {
      guard let scalar = Unicode.Scalar(value), Self.mayBeRemoved(scalar) else { continue }
      let refused = ThemeText.forbiddenScalars.contains { forbidden in forbidden.contains(value) }
      if !refused {
        accepted.append("U+" + String(value, radix: 16, uppercase: true))
      }
    }
    XCTAssertEqual(accepted, [])
  }

  /// Text reaches the rule and comes back whole through the C ABI: empty
  /// text, text that loses every character, a NUL, and text long enough
  /// that nothing is cut short.
  func testTextCrossesTheRulesInterfaceWhole() {
    XCTAssertEqual(ProviderText.displayable(""), "")
    XCTAssertEqual(ProviderText.displayable("\u{200B}\u{202E}\u{E0041}"), "")
    XCTAssertEqual(ProviderText.displayable("a\u{0}b"), "ab")
    let long = String(repeating: "Plan \u{845B}\u{E0100} \u{1F468}\u{200D}\u{1F469} ", count: 5_000)
    XCTAssertEqual(ProviderText.displayable(long), long)
  }
}
