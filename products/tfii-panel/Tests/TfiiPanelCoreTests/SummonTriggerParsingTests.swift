// The summon trigger's configuration text: every double tap and chord form
// parses, every refusal says why, and the encoder writes what the parser reads.

import XCTest

@testable import TfiiPanelCore

final class SummonTriggerParsingTests: XCTestCase {
  private func parsed(_ text: String, file: StaticString = #filePath, line: UInt = #line)
    -> SummonTrigger?
  {
    do {
      return try SummonTrigger(configurationText: text)
    } catch {
      XCTFail("\(text) refused: \(error)", file: file, line: line)
      return nil
    }
  }

  private func refusal(of text: String, file: StaticString = #filePath, line: UInt = #line)
    -> SummonTriggerRefusal?
  {
    do {
      let accepted = try SummonTrigger(configurationText: text)
      XCTFail("\(text) accepted as \(accepted)", file: file, line: line)
      return nil
    } catch {
      return error
    }
  }

  private func chord(_ modifiers: Set<ModifierFamily>, _ key: ChordKey) throws -> SummonTrigger {
    .chord(try KeyChord(modifiers: modifiers, key: key))
  }

  /// The keys that type a character: letters, digits, punctuation and space.
  /// Written out here, independently of the source, as the rule's own list.
  private static let characterKeyNames: Set<String> = Set(
    "abcdefghijklmnopqrstuvwxyz0123456789".map(String.init)
      + [
        "space", "minus", "equals", "left-bracket", "right-bracket", "backslash", "semicolon",
        "quote", "comma", "period", "slash", "grave",
      ])

  /// True for a chord section 13 allows but the Shift rule refuses.
  private func isShiftOnlyOnACharacter(_ modifiers: Set<ModifierFamily>, _ key: ChordKey) -> Bool {
    modifiers == [.shift] && Self.characterKeyNames.contains(key.rawValue)
  }

  /// Every non empty set of modifier families: the fifteen a chord can hold.
  private var everyModifierSet: [Set<ModifierFamily>] {
    let families = ModifierFamily.allCases
    return (1..<(1 << families.count)).map { mask in
      Set(
        families.indices.filter { index in mask & (1 << index) != 0 }.map { index in families[index]
        })
    }
  }

  // MARK: double taps

  func testEveryDoubleTapFormParses() {
    for modifier in ModifierKey.allCases {
      XCTAssertEqual(parsed("double \(modifier.rawValue)"), .doubleTap(modifier))
    }
  }

  func testTheDoubleTapNamesAreThoseDocumented() {
    XCTAssertEqual(
      ModifierKey.allCases.map(\.rawValue).sorted(),
      [
        "left-command", "left-control", "left-option", "left-shift",
        "right-command", "right-control", "right-option", "right-shift",
      ])
  }

  func testCaseAndSurroundingSpaceDoNotMatter() {
    XCTAssertEqual(parsed("  Double   Right-Command "), .doubleTap(.rightCommand))
    XCTAssertEqual(parsed("DOUBLE LEFT-OPTION"), .doubleTap(.leftOption))
  }

  func testTheStandardTriggerIsADoubleTapOfRightCommand() {
    XCTAssertEqual(SummonTrigger.standard, .doubleTap(.rightCommand))
    XCTAssertEqual(SummonTrigger.standard.configurationText, "double right-command")
  }

  // MARK: chords

  func testEveryChordKeyParsesWithEachModifier() throws {
    for key in ChordKey.allCases {
      for family in ModifierFamily.allCases where !isShiftOnlyOnACharacter([family], key) {
        XCTAssertEqual(parsed("\(family.rawValue)+\(key.rawValue)"), try chord([family], key))
      }
    }
  }

  func testEveryModifierSetParses() throws {
    for modifiers in everyModifierSet where !isShiftOnlyOnACharacter(modifiers, .space) {
      let text = (modifiers.map(\.rawValue) + ["space"]).joined(separator: "+")
      XCTAssertEqual(parsed(text), try chord(modifiers, .space), text)
    }
  }

  func testChordPartsMayComeInAnyOrderWithSpacesAroundThePlus() throws {
    XCTAssertEqual(parsed("space + Shift+command"), try chord([.shift, .command], .space))
    XCTAssertEqual(parsed("command+shift+space"), try chord([.shift, .command], .space))
  }

  func testTheChordKeyTableHoldsTheDocumentedKeys() {
    let names = Set(ChordKey.allCases.map(\.rawValue))
    for letter in "abcdefghijklmnopqrstuvwxyz" {
      XCTAssertTrue(names.contains(String(letter)), String(letter))
    }
    for digit in 0...9 {
      XCTAssertTrue(names.contains(String(digit)), String(digit))
    }
    for functionNumber in 1...20 {
      XCTAssertTrue(names.contains("f\(functionNumber)"), "f\(functionNumber)")
    }
    for named in [
      "space", "return", "tab", "escape", "delete", "forward-delete", "home", "end", "page-up",
      "page-down", "left-arrow", "right-arrow", "up-arrow", "down-arrow", "minus", "equals",
      "left-bracket", "right-bracket", "backslash", "semicolon", "quote", "comma", "period",
      "slash", "grave",
    ] {
      XCTAssertTrue(names.contains(named), named)
    }
    XCTAssertEqual(names.count, 26 + 10 + 20 + 25)
  }

  // MARK: encoding

  func testAChordIsWrittenWithItsModifiersInMenuOrder() throws {
    XCTAssertEqual(
      try chord([.command, .shift, .option, .control], .letterK).configurationText,
      "control+option+shift+command+k")
    XCTAssertEqual(try chord([.command, .shift], .space).configurationText, "shift+command+space")
  }

  func testEveryTriggerRoundTripsThroughItsConfigurationText() throws {
    var triggers = ModifierKey.allCases.map(SummonTrigger.doubleTap)
    for modifiers in everyModifierSet {
      for key in ChordKey.allCases where !isShiftOnlyOnACharacter(modifiers, key) {
        triggers.append(try chord(modifiers, key))
      }
    }
    for trigger in triggers {
      XCTAssertEqual(parsed(trigger.configurationText), trigger, trigger.configurationText)
    }
  }

  func testTheLongestTriggerFitsTheBound() throws {
    let longest = try chord(Set(ModifierFamily.allCases), .forwardDelete).configurationText
    XCTAssertLessThanOrEqual(longest.utf8.count, SummonTrigger.maximumConfigurationBytes)
  }

  // MARK: refusals

  func testEmptyTextIsRefused() {
    XCTAssertEqual(refusal(of: ""), .empty)
    XCTAssertEqual(refusal(of: "   "), .empty)
  }

  func testTextPastTheBoundIsRefusedBeforeParsing() {
    let maximum = SummonTrigger.maximumConfigurationBytes
    let atBound = String(repeating: "x", count: maximum)
    XCTAssertNotEqual(refusal(of: atBound), .tooLong(utf8ByteCount: maximum))
    let pastBound = "double right-command" + String(repeating: " ", count: maximum)
    XCTAssertEqual(refusal(of: pastBound), .tooLong(utf8ByteCount: pastBound.utf8.count))
    let multiByte = String(repeating: "é", count: maximum / 2 + 1)
    XCTAssertEqual(refusal(of: multiByte), .tooLong(utf8ByteCount: multiByte.utf8.count))
  }

  func testUnparseableDoubleTapsAreRefused() {
    XCTAssertEqual(refusal(of: "double"), .doubleTapWithoutModifier)
    XCTAssertEqual(refusal(of: "double right-command please"), .doubleTapWithExtraWords)
    XCTAssertEqual(refusal(of: "double right-cmd"), .unknownModifier("right-cmd"))
    XCTAssertEqual(
      refusal(of: "double right-command+space"), .unknownModifier("right-command+space"))
    XCTAssertEqual(refusal(of: "double space"), .unknownModifier("space"))
  }

  func testADoubleTapWithoutASideIsRefused() {
    for family in ModifierFamily.allCases {
      XCTAssertEqual(refusal(of: "double \(family.rawValue)"), .doubleTapNeedsSide(family))
    }
  }

  func testAChordWithNoModifierIsRefused() {
    XCTAssertEqual(refusal(of: "space"), .chordWithoutModifier(.space))
    XCTAssertEqual(refusal(of: "k"), .chordWithoutModifier(.letterK))
    XCTAssertThrowsError(try KeyChord(modifiers: [], key: .space)) { error in
      XCTAssertEqual(error as? SummonTriggerRefusal, .chordWithoutModifier(.space))
    }
  }

  func testUnparseableChordsAreRefused() {
    XCTAssertEqual(refusal(of: "banana"), .unknownChordPart("banana"))
    XCTAssertEqual(refusal(of: "command+banana"), .unknownChordPart("banana"))
    XCTAssertEqual(refusal(of: "command+page up"), .unknownChordPart("page up"))
    XCTAssertEqual(refusal(of: "comm\u{E1}nd+space"), .unknownChordPart("comm\u{E1}nd"))
    XCTAssertEqual(refusal(of: "command+"), .emptyChordPart)
    XCTAssertEqual(refusal(of: "command++space"), .emptyChordPart)
    XCTAssertEqual(refusal(of: "+space"), .emptyChordPart)
    XCTAssertEqual(refusal(of: "command+command+space"), .repeatedModifier(.command))
    XCTAssertEqual(refusal(of: "command+shift"), .chordWithoutKey)
    XCTAssertEqual(refusal(of: "command"), .chordWithoutKey)
    XCTAssertEqual(refusal(of: "command+a+b"), .chordWithMoreThanOneKey)
  }

  func testASidedModifierInAChordIsRefused() {
    for modifier in ModifierKey.allCases {
      XCTAssertEqual(refusal(of: "\(modifier.rawValue)+space"), .sidedModifierInChord(modifier))
    }
  }

  func testAModifierOnItsOwnIsRefused() {
    XCTAssertEqual(refusal(of: "right-command"), .modifierAlone(.rightCommand))
  }

  func testEveryRefusalExplainsItselfNamingWhatWasWrong() {
    let expectations: [(SummonTriggerRefusal, [String])] = [
      (.empty, ["empty"]),
      (.tooLong(utf8ByteCount: 70), ["70", "64"]),
      (.doubleTapWithoutModifier, ["double right-command"]),
      (.doubleTapWithExtraWords, ["double right-command"]),
      (.doubleTapNeedsSide(.option), ["left-option", "right-option"]),
      (.unknownModifier("right-cmd"), ["right-cmd"]),
      (.modifierAlone(.rightCommand), ["double right-command"]),
      (.emptyChordPart, ["+"]),
      (.unknownChordPart("banana"), ["banana"]),
      (.sidedModifierInChord(.leftShift), ["left-shift", "shift"]),
      (.repeatedModifier(.command), ["command"]),
      (.chordWithoutModifier(.space), ["space", "modifier"]),
      (.chordWithoutKey, ["key"]),
      (.chordWithMoreThanOneKey, ["one"]),
      (.whiteSpaceOtherThanSpace(position: 7), ["7", "space"]),
      (.shiftOnlyOnCharacterKey(.letterA), ["shift+a", "every application"]),
    ]
    for (refusal, expectedWords) in expectations {
      for word in expectedWords {
        XCTAssertTrue(
          refusal.explanation.contains(word), "\(refusal): \(refusal.explanation) lacks \(word)")
      }
    }
  }

  func testEveryRefusalHasACategoryForCounting() {
    XCTAssertEqual(SummonTriggerRefusal.empty.category, .empty)
    XCTAssertEqual(SummonTriggerRefusal.tooLong(utf8ByteCount: 70).category, .tooLong)
    XCTAssertEqual(SummonTriggerRefusal.unknownModifier("x").category, .unknownName)
    XCTAssertEqual(SummonTriggerRefusal.unknownChordPart("x").category, .unknownName)
    XCTAssertEqual(SummonTriggerRefusal.doubleTapNeedsSide(.shift).category, .malformedDoubleTap)
    XCTAssertEqual(
      SummonTriggerRefusal.chordWithoutModifier(.space).category, .chordWithoutModifier)
    XCTAssertEqual(SummonTriggerRefusal.chordWithoutKey.category, .malformedChord)
    XCTAssertEqual(
      SummonTriggerRefusal.whiteSpaceOtherThanSpace(position: 1).category, .disallowedWhiteSpace)
    XCTAssertEqual(
      SummonTriggerRefusal.shiftOnlyOnCharacterKey(.space).category, .shiftOnlyCharacterChord)
  }

  // MARK: strict names

  func testOnlyASCIINamesAreRecognised() {
    // U+212A KELVIN SIGN lower cases to k under Unicode rules; U+0130 to i.
    XCTAssertEqual(refusal(of: "option+\u{212A}"), .unknownChordPart("\u{212A}"))
    XCTAssertEqual(refusal(of: "command+bac\u{212A}slash"), .unknownChordPart("bac\u{212A}slash"))
    XCTAssertEqual(
      refusal(of: "double r\u{0130}ght-command"), .unknownModifier("r\u{0130}ght-command"))
    XCTAssertEqual(refusal(of: "option+\u{FF53}pace"), .unknownChordPart("\u{FF53}pace"))
    XCTAssertEqual(refusal(of: "option+\u{200B}space"), .unknownChordPart("\u{200B}space"))
    XCTAssertEqual(refusal(of: "option+space\u{0301}"), .unknownChordPart("space\u{0301}"))
    XCTAssertEqual(refusal(of: "option+\u{0301}space"), .unknownChordPart("\u{0301}space"))
  }

  func testWhiteSpaceOtherThanASpaceIsRefusedNamingItsPosition() {
    let cases: [(String, Int)] = [
      ("double\tright-command", 7),
      ("double\nright-command", 7),
      ("double\u{00A0}right-command", 7),
      ("double\u{3000}right-command", 7),
      ("double\u{2028}right-command", 7),
      ("option \t+ space", 8),
      ("\r\noption+space", 1),
      ("option+space\n", 13),
    ]
    for (text, position) in cases {
      XCTAssertEqual(
        refusal(of: text), .whiteSpaceOtherThanSpace(position: position), text.debugDescription)
    }
  }

  func testAnExplanationNeverRepeatsNonPrintingText() throws {
    let terminalEscape = try XCTUnwrap(refusal(of: "option+\u{1B}[2J"))
    XCTAssertFalse(terminalEscape.explanation.contains("\u{1B}"), terminalEscape.explanation)
    XCTAssertTrue(terminalEscape.explanation.contains("4"), terminalEscape.explanation)
    let rightToLeft = try XCTUnwrap(refusal(of: "double \u{202E}dnammoc-thgir"))
    XCTAssertFalse(rightToLeft.explanation.contains("\u{202E}"), rightToLeft.explanation)
    let lookAlike = try XCTUnwrap(refusal(of: "option+\u{212A}"))
    XCTAssertFalse(lookAlike.explanation.contains("\u{212A}"), lookAlike.explanation)
    let printable = try XCTUnwrap(refusal(of: "command+banana"))
    XCTAssertTrue(printable.explanation.contains("banana"), printable.explanation)
  }

  // MARK: Shift alone

  func testShiftAloneOnACharacterKeyIsRefused() {
    for name in Self.characterKeyNames {
      let key = ChordKey(rawValue: name)
      XCTAssertNotNil(key, name)
      if let key {
        XCTAssertEqual(refusal(of: "shift+\(name)"), .shiftOnlyOnCharacterKey(key), name)
        XCTAssertThrowsError(try KeyChord(modifiers: [.shift], key: key)) { error in
          XCTAssertEqual(error as? SummonTriggerRefusal, .shiftOnlyOnCharacterKey(key))
        }
      }
    }
  }

  func testShiftWithAFunctionOrNavigationKeyOrAnotherModifierIsAccepted() throws {
    for name in ["f1", "f20", "left-arrow", "page-down", "home", "tab", "escape", "return"] {
      XCTAssertNotNil(parsed("shift+\(name)"), name)
    }
    XCTAssertEqual(parsed("shift+command+k"), try chord([.shift, .command], .letterK))
    XCTAssertEqual(parsed("shift+option+space"), try chord([.shift, .option], .space))
  }

  func testTheCharacterKeysAreThoseThatTypeACharacter() {
    for key in ChordKey.allCases {
      XCTAssertEqual(
        key.typesACharacter, Self.characterKeyNames.contains(key.rawValue), key.rawValue)
    }
  }

  // MARK: virtual key codes

  func testEveryChordKeyHasItsOwnMacOSVirtualKeyCode() {
    let codes = ChordKey.allCases.map(\.macOSVirtualKeyCode)
    XCTAssertEqual(Set(codes).count, ChordKey.allCases.count)
    XCTAssertTrue(Set(codes).isDisjoint(with: ModifierKey.allCases.map(\.macOSVirtualKeyCode)))
    for key in ChordKey.allCases {
      XCTAssertEqual(ChordKey(macOSVirtualKeyCode: key.macOSVirtualKeyCode), key, key.rawValue)
    }
    XCTAssertNil(ChordKey(macOSVirtualKeyCode: 0x37))
  }

  func testChordKeyCodesMatchTheCarbonHeader() {
    // Values of kVK_ constants in HIToolbox Events.h, macOS 27.2 SDK.
    let expected: [(ChordKey, UInt16)] = [
      (.letterA, 0x00), (.letterB, 0x0B), (.letterK, 0x28), (.letterZ, 0x06), (.digit0, 0x1D),
      (.digit5, 0x17), (.function1, 0x7A), (.function13, 0x69), (.function20, 0x5A),
      (.space, 0x31), (.returnKey, 0x24), (.tab, 0x30), (.escape, 0x35), (.delete, 0x33),
      (.forwardDelete, 0x75), (.home, 0x73), (.end, 0x77), (.pageUp, 0x74), (.pageDown, 0x79),
      (.leftArrow, 0x7B), (.rightArrow, 0x7C), (.upArrow, 0x7E), (.downArrow, 0x7D),
      (.minus, 0x1B), (.equals, 0x18), (.leftBracket, 0x21), (.rightBracket, 0x1E),
      (.backslash, 0x2A), (.semicolon, 0x29), (.quote, 0x27), (.comma, 0x2B), (.period, 0x2F),
      (.slash, 0x2C), (.grave, 0x32),
    ]
    for (key, code) in expected {
      XCTAssertEqual(key.macOSVirtualKeyCode, code, key.rawValue)
    }
  }
}
