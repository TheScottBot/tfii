import Foundation
import TfiiPanelModel
import XCTest

/// Provider text loses what the command line strips (section 12), so a
/// title cannot reorder, hide or break the panel's own words.
final class ProviderTextTests: XCTestCase {
  /// Re-aimed by test-F1 (14 December 2026): since F1 the deprecated format
  /// characters U+206A to U+206F are removed too, so the neighbour just past
  /// them is U+2070, a superscript zero. Since T29 the panel holds no table
  /// of its own, so the disguising characters' ranges are listed here, from
  /// the crate's `DISGUISING_CHARACTERS` as F1 settled them.
  func testEveryDisguisingCharacterIsRemovedAndItsNeighboursKept() throws {
    let disguisingCharacters: [ClosedRange<UInt32>] = [
      0x00AD...0x00AD, 0x034F...0x034F, 0x061C...0x061C, 0x115F...0x1160, 0x17B4...0x17B5,
      0x180E...0x180E, 0x200B...0x200B, 0x200E...0x200F, 0x2028...0x202E, 0x2060...0x206F,
      0x3164...0x3164, 0xFEFF...0xFEFF, 0xFFA0...0xFFA0, 0xFFF0...0xFFFB, 0x1_3430...0x1_343F,
      0x1_6FE4...0x1_6FE4, 0x1_BCA0...0x1_BCA3, 0x1_D173...0x1_D17A, 0xE_0000...0xE_00FF,
      0xE_01F0...0xE_0FFF,
    ]
    for range in disguisingCharacters {
      for value in [range.lowerBound, range.upperBound] {
        let scalar = try XCTUnwrap(Unicode.Scalar(value))
        XCTAssertEqual(
          ProviderText.displayable("a\(scalar)b"), "ab",
          "U+\(String(value, radix: 16, uppercase: true)) kept")
      }
    }
    let neighbours = "\u{061B}\u{200A}\u{2027}\u{202F}\u{205F}\u{2070}\u{FEFE}"
    XCTAssertEqual(ProviderText.displayable(neighbours), neighbours)
  }

  /// The command line and the panel cannot drift apart. Re-aimed by test-F1
  /// (14 December 2026): the command line no longer holds a table of its
  /// own; it takes the rule from `shared/rust/tfii-displayable-text`, which
  /// the panel too calls, through `tfii_displayable_text`, since T29. This
  /// checks the command line still takes both its stripping and its machine
  /// output escapes from that crate and has not grown a table again.
  func testTheCommandLineTakesItsSetFromTheSharedRule() throws {
    var directory = URL(fileURLWithPath: #filePath)
    for _ in 0..<4 {
      directory.deleteLastPathComponent()
    }
    let source = try String(
      contentsOf: directory.appendingPathComponent("tfii-cli/src/terminal_text.rs"),
      encoding: .utf8)
    XCTAssertTrue(source.contains("tfii_displayable_text::displayable(text)"))
    XCTAssertTrue(source.contains("tfii_displayable_text::may_be_removed(character)"))
    XCTAssertFalse(source.contains("pub const"), "a table of the command line's own")
  }
}
