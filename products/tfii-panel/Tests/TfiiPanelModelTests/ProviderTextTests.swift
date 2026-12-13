import Foundation
import TfiiPanelModel
import XCTest

/// Provider text loses what the command line strips (section 12), so a
/// title cannot reorder, hide or break the panel's own words.
final class ProviderTextTests: XCTestCase {
  func testEveryDisguisingCharacterIsRemovedAndItsNeighboursKept() throws {
    for range in ProviderText.disguisingCharacters {
      for value in [range.lowerBound, range.upperBound] {
        let scalar = try XCTUnwrap(Unicode.Scalar(value))
        XCTAssertEqual(
          ProviderText.displayable("a\(scalar)b"), "ab",
          "U+\(String(value, radix: 16, uppercase: true)) kept")
      }
    }
    let neighbours = "\u{061B}\u{200A}\u{2027}\u{202F}\u{205F}\u{206A}\u{FEFE}"
    XCTAssertEqual(ProviderText.displayable(neighbours), neighbours)
  }

  /// The set is the command line's, read from its source, so the two cannot
  /// drift apart until they share one source.
  func testTheSetIsExactlyTheCommandLinesDisguisingCharacters() throws {
    var directory = URL(fileURLWithPath: #filePath)
    for _ in 0..<4 {
      directory.deleteLastPathComponent()
    }
    let source = try String(
      contentsOf: directory.appendingPathComponent("tfii-cli/src/terminal_text.rs"),
      encoding: .utf8)
    let start = try XCTUnwrap(source.range(of: "DISGUISING_CHARACTERS: &[(u32, u32)] = &["))
    let end = try XCTUnwrap(source.range(of: "];", range: start.upperBound..<source.endIndex))
    let table = source[start.upperBound..<end.lowerBound]
    let pairs = try NSRegularExpression(pattern: "\\(0x([0-9A-F]+), 0x([0-9A-F]+)\\)")
      .matches(in: String(table), range: NSRange(table.startIndex..., in: table))
      .map { match -> ClosedRange<UInt32> in
        let text = String(table)
        let first = UInt32(text[Range(match.range(at: 1), in: text)!], radix: 16)!
        let last = UInt32(text[Range(match.range(at: 2), in: text)!], radix: 16)!
        return first...last
      }
    XCTAssertFalse(pairs.isEmpty)
    XCTAssertEqual(ProviderText.disguisingCharacters, pairs)
  }
}
