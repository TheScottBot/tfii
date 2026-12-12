// Independent probes of the panel core (tracker entry T4), written by the test
// stage against section 13 and the datum rather than against the code. Tests
// named testSuggestion... pin down current behaviour that the report suggests
// changing; they pass. Every other test asserts a rule of section 13 or the
// datum. The second round, after the rework, re-aimed the probes whose rules
// changed (revision 17) and added the modifier flag, key code, white space and
// once per trigger warning probes.

import XCTest

@testable import TfiiPanelCore

final class IndependentPanelCoreProbeTests: XCTestCase {
  private let standardMilliseconds = DoubleTapInterval.standard.milliseconds

  private func event(_ kind: KeyboardEvent.Kind, at moment: Duration) -> KeyboardEvent {
    KeyboardEvent(kind, at: moment)
  }

  private func accepted(_ text: String, file: StaticString = #filePath, line: UInt = #line)
    -> SummonTrigger?
  {
    do {
      return try SummonTrigger(configurationText: text)
    } catch {
      XCTFail("\(text.debugDescription) refused: \(error)", file: file, line: line)
      return nil
    }
  }

  private func refusal(of text: String, file: StaticString = #filePath, line: UInt = #line)
    -> SummonTriggerRefusal?
  {
    do {
      let trigger = try SummonTrigger(configurationText: text)
      XCTFail("\(text.debugDescription) accepted as \(trigger)", file: file, line: line)
      return nil
    } catch {
      return error
    }
  }

  private func configured(_ text: String, file: StaticString = #filePath, line: UInt = #line)
    -> SummonTriggerConfiguration?
  {
    do {
      return try SummonTriggerConfiguration(configurationText: text, platform: .macOS)
    } catch {
      XCTFail("\(text.debugDescription) refused: \(error)", file: file, line: line)
      return nil
    }
  }

  private var macOSEntries: [TriggerClash] { TriggerClashTable.entries(on: .macOS) ?? [] }

  private func permutations<Element>(of elements: [Element]) -> [[Element]] {
    guard elements.count > 1 else { return [elements] }
    var arrangements: [[Element]] = []
    for index in elements.indices {
      var remaining = elements
      let first = remaining.remove(at: index)
      for rest in permutations(of: remaining) {
        arrangements.append([first] + rest)
      }
    }
    return arrangements
  }

  // MARK: interval boundaries

  func testEveryBoundaryExactlyAtTheIntervalStillSummons() {
    let edge = standardMilliseconds
    let events =
      tap(.rightCommand, pressedAt: 0, releasedAt: edge)
      + tap(.rightCommand, pressedAt: edge, releasedAt: 2 * edge)
    XCTAssertEqual(
      decisions(watching: .rightCommand, for: events), [.noSummon, .noSummon, .noSummon, .summon])
  }

  func testOneNanosecondPastTheIntervalAtEachBoundaryNeverSummons() {
    let edge = Duration.milliseconds(standardMilliseconds)
    let pastEdge = edge + .nanoseconds(1)
    let lateFirstRelease = [
      event(.modifierPressed(.rightCommand), at: .zero),
      event(.modifierReleased(.rightCommand), at: pastEdge),
      event(.modifierPressed(.rightCommand), at: pastEdge),
      event(.modifierReleased(.rightCommand), at: pastEdge + .milliseconds(10)),
    ]
    let lateSecondPress = [
      event(.modifierPressed(.rightCommand), at: .zero),
      event(.modifierReleased(.rightCommand), at: .milliseconds(50)),
      event(.modifierPressed(.rightCommand), at: pastEdge),
      event(.modifierReleased(.rightCommand), at: pastEdge + .milliseconds(10)),
    ]
    let lateSecondRelease = [
      event(.modifierPressed(.rightCommand), at: .zero),
      event(.modifierReleased(.rightCommand), at: .milliseconds(50)),
      event(.modifierPressed(.rightCommand), at: .milliseconds(100)),
      event(.modifierReleased(.rightCommand), at: .milliseconds(100) + pastEdge),
    ]
    for (label, events) in [
      ("first hold", lateFirstRelease), ("second press", lateSecondPress),
      ("second hold", lateSecondRelease),
    ] {
      XCTAssertEqual(summonCount(watching: .rightCommand, for: events), 0, label)
    }
  }

  func testZeroLengthTapsAtOneInstantSummon() {
    let events =
      tap(.rightCommand, pressedAt: 0, releasedAt: 0)
      + tap(.rightCommand, pressedAt: 0, releasedAt: 0)
    XCTAssertEqual(summonCount(watching: .rightCommand, for: events), 1)
  }

  func testTheNarrowestAndWidestIntervalsHoldTheirEdges() throws {
    for milliseconds in [
      DoubleTapInterval.configurableMilliseconds.lowerBound,
      DoubleTapInterval.configurableMilliseconds.upperBound,
    ] {
      let interval = try DoubleTapInterval(milliseconds: milliseconds)
      let onEdge =
        tap(.leftShift, pressedAt: 0, releasedAt: 1)
        + tap(.leftShift, pressedAt: milliseconds, releasedAt: milliseconds + 1)
      let pastEdge =
        tap(.leftShift, pressedAt: 0, releasedAt: 1)
        + tap(.leftShift, pressedAt: milliseconds + 1, releasedAt: milliseconds + 2)
      XCTAssertEqual(summonCount(watching: .leftShift, interval: interval, for: onEdge), 1)
      XCTAssertEqual(summonCount(watching: .leftShift, interval: interval, for: pastEdge), 0)
    }
  }

  func testTimeRunningBackwardsDuringTheSecondHoldDropsTheTapAndRecovers() {
    let backwards =
      tap(.rightCommand, pressedAt: 1000, releasedAt: 1050)
      + [
        pressed(.rightCommand, atMilliseconds: 1150),
        released(.rightCommand, atMilliseconds: 1100),
      ]
      + tap(.rightCommand, pressedAt: 1200, releasedAt: 1250)
      + tap(.rightCommand, pressedAt: 1350, releasedAt: 1400)
    XCTAssertEqual(
      decisions(watching: .rightCommand, for: backwards),
      [.noSummon, .noSummon, .noSummon, .noSummon, .noSummon, .noSummon, .noSummon, .summon])
  }

  func testASecondPressStampedBeforeTheFirstNeverSummonsWithIt() {
    let events =
      tap(.rightCommand, pressedAt: 1000, releasedAt: 1050)
      + tap(.rightCommand, pressedAt: 900, releasedAt: 950)
    XCTAssertEqual(summonCount(watching: .rightCommand, for: events), 0)
  }

  func testTimestampsAtTheEdgesOfDurationNeitherTrapNorMisfire() {
    let latest = Duration.seconds(Int64.max)
    let earliest = Duration.seconds(Int64.min)
    let nearTheTop = [
      event(.modifierPressed(.rightCommand), at: latest - .milliseconds(300)),
      event(.modifierReleased(.rightCommand), at: latest - .milliseconds(250)),
      event(.modifierPressed(.rightCommand), at: latest - .milliseconds(100)),
      event(.modifierReleased(.rightCommand), at: latest),
    ]
    XCTAssertEqual(summonCount(watching: .rightCommand, for: nearTheTop), 1)

    let acrossEverything = [
      event(.modifierPressed(.rightCommand), at: earliest),
      event(.modifierReleased(.rightCommand), at: earliest + .milliseconds(50)),
      event(.modifierPressed(.rightCommand), at: latest - .milliseconds(50)),
      event(.modifierReleased(.rightCommand), at: latest),
    ]
    XCTAssertEqual(summonCount(watching: .rightCommand, for: acrossEverything), 0)

    let backwardsAcrossEverything = [
      event(.modifierPressed(.rightCommand), at: latest),
      event(.modifierReleased(.rightCommand), at: earliest),
      event(.modifierPressed(.rightCommand), at: earliest + .milliseconds(10)),
      event(.modifierReleased(.rightCommand), at: earliest + .milliseconds(20)),
    ]
    XCTAssertEqual(summonCount(watching: .rightCommand, for: backwardsAcrossEverything), 0)
  }

  // MARK: event order

  func testATripleTapSummonsOnceAndAQuadrupleTapSummonsTwice() {
    let triple =
      tap(.rightCommand, pressedAt: 0, releasedAt: 40)
      + tap(.rightCommand, pressedAt: 100, releasedAt: 140)
      + tap(.rightCommand, pressedAt: 200, releasedAt: 240)
    XCTAssertEqual(
      decisions(watching: .rightCommand, for: triple),
      [.noSummon, .noSummon, .noSummon, .summon, .noSummon, .noSummon])
    let quadruple = triple + tap(.rightCommand, pressedAt: 300, releasedAt: 340)
    XCTAssertEqual(summonCount(watching: .rightCommand, for: quadruple), 2)
  }

  func testATapThenAHoldNeverSummons() {
    let events =
      tap(.rightOption, pressedAt: 0, releasedAt: 40)
      + tap(.rightOption, pressedAt: 100, releasedAt: 100 + standardMilliseconds + 1)
    XCTAssertEqual(summonCount(watching: .rightOption, for: events), 0)
  }

  func testTheOtherSideInterleavedAtAnyPointNeverSummons() {
    for watched in ModifierKey.allCases {
      let otherSide = ModifierKey.allCases.first { candidate in
        candidate.family == watched.family && candidate != watched
      }
      guard let otherSide else {
        XCTFail("\(watched.rawValue) has no other side")
        continue
      }
      let overlappingFirst = [
        pressed(watched, atMilliseconds: 0),
        pressed(otherSide, atMilliseconds: 10),
        released(otherSide, atMilliseconds: 20),
        released(watched, atMilliseconds: 40),
      ]
      let overlappingSecond =
        tap(watched, pressedAt: 0, releasedAt: 40) + [
          pressed(watched, atMilliseconds: 100),
          pressed(otherSide, atMilliseconds: 110),
          released(watched, atMilliseconds: 130),
          released(otherSide, atMilliseconds: 140),
        ]
      let alternating =
        tap(watched, pressedAt: 0, releasedAt: 40)
        + tap(otherSide, pressedAt: 60, releasedAt: 80)
        + tap(watched, pressedAt: 100, releasedAt: 140)
      for (label, events) in [
        (
          "other side inside the first tap, then a tap",
          overlappingFirst
            + tap(watched, pressedAt: 100, releasedAt: 140)
        ),
        ("other side inside the second tap", overlappingSecond),
        ("other side tapped between", alternating),
      ] {
        XCTAssertEqual(summonCount(watching: watched, for: events), 0, "\(watched): \(label)")
      }
    }
  }

  func testAnyKeyOrOtherModifierInAnyPhaseResetsForEveryWatchedModifier() {
    for watched in ModifierKey.allCases {
      var interruptions: [(String, (Int) -> [KeyboardEvent])] = [
        ("a key", { moment in [keyPressed(atMilliseconds: moment)] })
      ]
      for other in ModifierKey.allCases where other != watched {
        interruptions.append(
          (
            other.rawValue,
            { moment in
              [
                pressed(other, atMilliseconds: moment),
                released(other, atMilliseconds: moment + 1),
              ]
            }
          ))
      }
      for (label, interruption) in interruptions {
        let duringFirstHold =
          [pressed(watched, atMilliseconds: 0)] + interruption(10)
          + [released(watched, atMilliseconds: 40)]
          + tap(watched, pressedAt: 100, releasedAt: 140)
        let betweenTaps =
          tap(watched, pressedAt: 0, releasedAt: 40) + interruption(60)
          + tap(watched, pressedAt: 100, releasedAt: 140)
        let duringSecondHold =
          tap(watched, pressedAt: 0, releasedAt: 40)
          + [pressed(watched, atMilliseconds: 100)] + interruption(110)
          + [released(watched, atMilliseconds: 140)]
        for (phase, events) in [
          ("first hold", duringFirstHold), ("between", betweenTaps),
          ("second hold", duringSecondHold),
        ] {
          XCTAssertEqual(
            summonCount(watching: watched, for: events), 0, "\(watched) \(label) \(phase)")
        }
      }
    }
  }

  func testOptionWithALetterInEachTapAndThenARealDoubleTapSummonsOnlyForTheRealOne() {
    let optionLetterTwice = [
      pressed(.leftOption, atMilliseconds: 0),
      keyPressed(atMilliseconds: 20),
      released(.leftOption, atMilliseconds: 40),
      pressed(.leftOption, atMilliseconds: 100),
      keyPressed(atMilliseconds: 120),
      released(.leftOption, atMilliseconds: 140),
    ]
    let realDoubleTap =
      tap(.leftOption, pressedAt: 1000, releasedAt: 1040)
      + tap(.leftOption, pressedAt: 1100, releasedAt: 1140)
    XCTAssertEqual(
      decisions(watching: .leftOption, for: optionLetterTwice + realDoubleTap).lastIndex(
        of: .summon), 9)
    XCTAssertEqual(summonCount(watching: .leftOption, for: optionLetterTwice + realDoubleTap), 1)
  }

  func testALostReleaseNeverDeafensTheDetectorAndResetStillWorks() {
    var detector = DoubleTapDetector(modifier: .rightCommand)
    // Left Shift goes down and its release is lost; later flags show it up.
    _ = detector.observe(pressed(.leftShift, atMilliseconds: 0))
    let afterLostRelease =
      tap(.rightCommand, pressedAt: 100, releasedAt: 140)
      + tap(.rightCommand, pressedAt: 200, releasedAt: 240)
    XCTAssertEqual(afterLostRelease.map { event in detector.observe(event) }.last, .summon)
    // Left Shift really held: every event's flags show it, so nothing counts.
    let stillHeld =
      tap(.rightCommand, pressedAt: 300, releasedAt: 340, alsoHeld: [.leftShift])
      + tap(.rightCommand, pressedAt: 400, releasedAt: 440, alsoHeld: [.leftShift])
    XCTAssertFalse(stillHeld.map { event in detector.observe(event) }.contains(.summon))
    detector.reset()
    let afterReset =
      tap(.rightCommand, pressedAt: 500, releasedAt: 540)
      + tap(.rightCommand, pressedAt: 600, releasedAt: 640)
    XCTAssertEqual(afterReset.map { event in detector.observe(event) }.last, .summon)
  }

  func testALostReleaseOfTheWatchedModifierDoesNotWedgeTheDetector() {
    let events =
      [
        pressed(.rightCommand, atMilliseconds: 0),
        // Release lost; the next press arrives much later.
        pressed(.rightCommand, atMilliseconds: 5000),
        released(.rightCommand, atMilliseconds: 5040),
      ] + tap(.rightCommand, pressedAt: 5100, releasedAt: 5140)
    XCTAssertEqual(summonCount(watching: .rightCommand, for: events), 1)
  }

  // MARK: parsing

  func testEveryDoubleTapParsesInAnyCaseAndItsCanonicalFormIsStable() {
    for modifier in ModifierKey.allCases {
      let spellings = [
        "double \(modifier.rawValue)", "DOUBLE \(modifier.rawValue.uppercased())",
        "Double \(modifier.rawValue.capitalized)", "  double   \(modifier.rawValue)  ",
      ]
      for spelling in spellings {
        guard let trigger = accepted(spelling) else { continue }
        XCTAssertEqual(trigger, .doubleTap(modifier), spelling)
        let canonical = trigger.configurationText
        XCTAssertEqual(accepted(canonical)?.configurationText, canonical, spelling)
      }
    }
  }

  func testEveryChordInEveryWrittenOrderAndCaseHasOneCanonicalForm() throws {
    let families = ModifierFamily.allCases
    for mask in 1..<(1 << families.count) {
      let modifiers = families.indices.filter { index in mask & (1 << index) != 0 }
        .map { index in families[index] }
      for key in [ChordKey.space, .forwardDelete, .letterK, .function20, .digit0] {
        let shiftAloneOnCharacter = modifiers == [.shift] && key.typesACharacter
        let expected: SummonTrigger? =
          shiftAloneOnCharacter
          ? nil : SummonTrigger.chord(try KeyChord(modifiers: Set(modifiers), key: key))
        for arrangement in permutations(of: modifiers.map(\.rawValue) + [key.rawValue]) {
          for separator in ["+", " + ", "+ ", " +"] {
            let written = arrangement.joined(separator: separator)
            for spelling in [written, written.uppercased()] {
              guard spelling.utf8.count <= SummonTrigger.maximumConfigurationBytes else {
                continue
              }
              guard let expected else {
                XCTAssertEqual(refusal(of: spelling), .shiftOnlyOnCharacterKey(key), spelling)
                continue
              }
              guard let trigger = accepted(spelling) else { continue }
              XCTAssertEqual(trigger, expected, spelling)
              XCTAssertEqual(trigger.configurationText, expected.configurationText, spelling)
            }
          }
        }
        if let expected {
          XCTAssertEqual(
            accepted(expected.configurationText)?.configurationText, expected.configurationText)
        }
      }
    }
  }

  func testUnicodeLookAlikesAndInvisibleCharactersAreRefused() {
    let lookAlikes = [
      "option\u{FF0B}space",  // full width plus sign
      "option\u{2795}space",  // heavy plus sign
      "\u{FF4F}ption+space",  // full width small o
      "option+\u{0455}pace",  // Cyrillic small dze
      "double r\u{0130}ght-command",  // capital I with dot above
      "double right\u{2010}command",  // Unicode hyphen
      "double right\u{2011}command",  // non breaking hyphen
      "option+\u{200B}space",  // zero width space
      "\u{FEFF}option+space",  // byte order mark
      "option+space\u{0301}",  // combining acute accent
      "option+\u{0301}space",  // combining mark on the plus sign
      "option+space\u{FE0F}",  // variation selector
    ]
    for text in lookAlikes {
      _ = refusal(of: text)
    }
  }

  func testTheKelvinSignIsNotTheLetterK() {
    // U+212A KELVIN SIGN lowercases to ASCII k under Unicode case folding; the
    // first round accepted these as option+k and command+backslash.
    XCTAssertEqual(refusal(of: "option+\u{212A}")?.category, .unknownName)
    XCTAssertEqual(refusal(of: "command+bac\u{212A}slash")?.category, .unknownName)
    XCTAssertEqual(refusal(of: "double right-command\u{212A}")?.category, .unknownName)
  }

  func testWhiteSpaceOtherThanASpaceIsRefusedAtItsPosition() {
    let cases: [(String, Int)] = [
      ("double\tright-command", 7), ("double\nright-command", 7),
      ("double\u{00A0}right-command", 7), ("double\u{3000}right-command", 7),
      ("double\u{2028}right-command", 7), ("option\n+\tspace", 7),
      ("\r\noption+space\r\n", 1), ("option+space\t", 13), ("\toption+space", 1),
      // A decomposed e is two scalars, so the tab is the third scalar.
      ("e\u{0301}\toption", 3),
      // Refused for its white space before anything else is judged.
      ("zzz\tzzz", 4), ("\t", 1),
    ]
    for (text, position) in cases {
      let refused = refusal(of: text)
      XCTAssertEqual(refused, .whiteSpaceOtherThanSpace(position: position), text.debugDescription)
      XCTAssertEqual(refused?.category, .disallowedWhiteSpace, text.debugDescription)
      XCTAssertTrue(
        refused?.explanation.contains("Character \(position) ") ?? false, text.debugDescription)
    }
  }

  func testEveryUnicodeWhiteSpaceScalarButTheSpaceIsRefused() {
    var whiteSpaceScalars: [Unicode.Scalar] = []
    for value in UInt32(0)...0x3000 {
      guard let scalar = Unicode.Scalar(value), scalar.properties.isWhitespace else { continue }
      whiteSpaceScalars.append(scalar)
    }
    let expected: [UInt32] =
      Array(0x09...0x0D) + [0x20, 0x85, 0xA0, 0x1680] + Array(0x2000...0x200A)
      + [0x2028, 0x2029, 0x202F, 0x205F, 0x3000]
    XCTAssertEqual(whiteSpaceScalars.map(\.value), expected)
    for scalar in whiteSpaceScalars where scalar != " " {
      let text = "option+" + String(Character(scalar)) + "space"
      XCTAssertEqual(
        refusal(of: text), .whiteSpaceOtherThanSpace(position: 8), text.debugDescription)
    }
    for invisible: Unicode.Scalar in ["\u{200B}", "\u{180E}", "\u{FEFF}", "\u{2060}"] {
      let text = "option+" + String(Character(invisible)) + "space"
      XCTAssertEqual(refusal(of: text)?.category, .unknownName, text.debugDescription)
    }
  }

  func testTheLengthBoundIsJudgedBeforeWhiteSpace() {
    let text = "\t" + String(repeating: " ", count: SummonTrigger.maximumConfigurationBytes)
    XCTAssertEqual(refusal(of: text), .tooLong(utf8ByteCount: 65))
  }

  func testTheByteBoundCountsUTF8BytesIncludingSurroundingSpace() {
    let core = "option+space"
    let paddedToBound =
      String(repeating: " ", count: SummonTrigger.maximumConfigurationBytes - core.utf8.count)
      + core
    XCTAssertEqual(paddedToBound.utf8.count, SummonTrigger.maximumConfigurationBytes)
    XCTAssertNotNil(accepted(paddedToBound))
    XCTAssertEqual(refusal(of: " " + paddedToBound), .tooLong(utf8ByteCount: 65))

    // Twenty six non breaking spaces are 52 bytes but 26 characters: within the
    // bound they reach the white space rule, one more passes the bound.
    let multibytePadding = String(repeating: "\u{00A0}", count: 26)
    XCTAssertEqual(refusal(of: multibytePadding + core), .whiteSpaceOtherThanSpace(position: 1))
    XCTAssertEqual(
      refusal(of: multibytePadding + "\u{00A0}" + core), .tooLong(utf8ByteCount: 66))
    XCTAssertEqual(
      refusal(of: String(repeating: "\u{00E9}", count: 32)).map(\.category), .unknownName)
    XCTAssertEqual(
      refusal(of: String(repeating: "\u{00E9}", count: 33)), .tooLong(utf8ByteCount: 66))
    XCTAssertEqual(
      refusal(of: String(repeating: "\u{1F600}", count: 17)), .tooLong(utf8ByteCount: 68))
    XCTAssertEqual(refusal(of: String(repeating: " ", count: 65)), .tooLong(utf8ByteCount: 65))
    XCTAssertEqual(refusal(of: String(repeating: " ", count: 64)), .empty)
  }

  func testEveryEmptyPartIsRefusedAsAnEmptyPart() {
    for text in [
      "+", " + ", "++", "option+", "+space", "option++space", "option+ +space",
      "option + + space", "+option+space+",
    ] {
      XCTAssertEqual(refusal(of: text), .emptyChordPart, text.debugDescription)
    }
    XCTAssertEqual(refusal(of: "double\u{00A0}"), .whiteSpaceOtherThanSpace(position: 7))
    XCTAssertEqual(refusal(of: "double "), .doubleTapWithoutModifier)
    XCTAssertEqual(refusal(of: "double"), .doubleTapWithoutModifier)
  }

  func testMixedFormsAreRefused() {
    XCTAssertEqual(refusal(of: "double option+space"), .unknownModifier("option+space"))
    XCTAssertEqual(refusal(of: "double+space"), .unknownChordPart("double"))
    XCTAssertEqual(refusal(of: "double double right-command"), .doubleTapWithExtraWords)
    XCTAssertEqual(
      refusal(of: "right-command right-command"),
      .unknownChordPart(
        "right-command right-command"))
    XCTAssertEqual(refusal(of: "option+page up"), .unknownChordPart("page up"))
    XCTAssertEqual(refusal(of: "option+space+space"), .chordWithMoreThanOneKey)
    XCTAssertEqual(refusal(of: "option+shift+option+k"), .repeatedModifier(.option))
  }

  func testEveryRefusalHasAnExplanationAndEveryCategoryIsReachable() {
    let samples = [
      "", String(repeating: "x", count: 65), "double", "double a b", "double command",
      "double fn", "left-shift", "option++k", "option+fn", "left-option+k",
      "option+option+k", "k", "option+shift", "option+k+j", "option+\tk", "shift+a",
    ]
    var categoriesSeen: Set<SummonTriggerRefusalCategory> = []
    for text in samples {
      guard let refused = refusal(of: text) else { continue }
      XCTAssertFalse(refused.explanation.isEmpty, text)
      categoriesSeen.insert(refused.category)
    }
    XCTAssertEqual(categoriesSeen, Set(SummonTriggerRefusalCategory.allCases))
    do {
      _ = try DoubleTapInterval(milliseconds: 99)
      XCTFail("99 milliseconds accepted")
    } catch {
      XCTAssertEqual(error.category, .outsideConfigurableRange)
    }
  }

  func testNoExplanationRepeatsAnythingButPrintableASCII() {
    let hostile = [
      "option+\u{1B}[2J", "double \u{1B}[31mright", "option+\u{202E}ecaps", "option+\u{0000}",
      "option+\u{007F}", "option+\u{212A}", "double r\u{0456}ght-command", "option+\u{200B}",
      "\u{1B}", "option+e\u{0301}",
    ]
    for text in hostile {
      guard let refused = refusal(of: text) else { continue }
      let printableOnly = refused.explanation.unicodeScalars.allSatisfy { scalar in
        (0x20...0x7E).contains(scalar.value)
      }
      XCTAssertTrue(
        printableOnly, "\(text.debugDescription): \(refused.explanation.debugDescription)")
    }
    // A printable ASCII part is still named, so the person can find it.
    XCTAssertTrue(refusal(of: "option+zz")?.explanation.contains("zz") ?? false)
    XCTAssertTrue(refusal(of: "double zz")?.explanation.contains("zz") ?? false)
  }

  func testShiftAloneIsRefusedExactlyOnTheKeysThatTypeACharacter() throws {
    // Section 13, revision 17: a letter, digit, punctuation or Space.
    let punctuation: Set<ChordKey> = [
      .minus, .equals, .leftBracket, .rightBracket, .backslash, .semicolon, .quote, .comma,
      .period, .slash, .grave,
    ]
    for key in ChordKey.allCases {
      let name = key.rawValue
      let isLetterOrDigit =
        name.count == 1
        && name.unicodeScalars.allSatisfy { scalar in
          ("a"..."z").contains(scalar) || ("0"..."9").contains(scalar)
        }
      let typesACharacter = isLetterOrDigit || key == .space || punctuation.contains(key)
      XCTAssertEqual(key.typesACharacter, typesACharacter, name)
      for spelling in ["shift+\(name)", "\(name) + SHIFT"] {
        if typesACharacter {
          let refused = refusal(of: spelling)
          XCTAssertEqual(refused, .shiftOnlyOnCharacterKey(key), spelling)
          XCTAssertEqual(refused?.category, .shiftOnlyCharacterChord, spelling)
        } else {
          XCTAssertEqual(accepted(spelling), .chord(try KeyChord(modifiers: [.shift], key: key)))
        }
      }
      if typesACharacter {
        XCTAssertThrowsError(try KeyChord(modifiers: [.shift], key: key)) { error in
          XCTAssertEqual(error as? SummonTriggerRefusal, .shiftOnlyOnCharacterKey(key))
        }
      }
      for partner in ModifierFamily.allCases where partner != .shift {
        XCTAssertNotNil(accepted("shift+\(partner.rawValue)+\(name)"), name)
      }
    }
  }

  func testSuggestionOptionAloneOnACharacterKeyIsAccepted() {
    // Option with a letter types a special character (option+e is a dead key,
    // option+k types a ring), which section 13 protects from the double tap;
    // as a hot key option+e takes that character from every application.
    XCTAssertNotNil(try? SummonTrigger(configurationText: "option+e"))
    XCTAssertNotNil(try? SummonTrigger(configurationText: "option+k"))
  }

  func testIntervalsOutsideTheRangeAreRefusedNamingTheValue() {
    for milliseconds in [Int.min, -1, 0, 99, 1001, Int.max] {
      do {
        _ = try DoubleTapInterval(milliseconds: milliseconds)
        XCTFail("\(milliseconds) accepted")
      } catch {
        XCTAssertEqual(error, .outsideConfigurableRange(milliseconds: milliseconds))
        XCTAssertTrue(error.explanation.contains(String(milliseconds)))
      }
    }
  }

  // MARK: clash table

  func testEveryDoubleTapOnEitherSideWarnsNamingTheClashAndIsAccepted() {
    for entry in macOSEntries {
      guard case .doubleTapOfEitherSide(let family) = entry.pattern else { continue }
      for modifier in ModifierKey.allCases where modifier.family == family {
        let text = "DOUBLE \(modifier.rawValue.uppercased())"
        guard let configuration = configured(text) else { continue }
        XCTAssertEqual(configuration.trigger, .doubleTap(modifier))
        XCTAssertTrue(configuration.clashes.contains(entry), text)
        XCTAssertTrue(
          configuration.warnings.contains { warning in warning.contains(entry.boundBy) }, text)
        XCTAssertTrue(
          configuration.warnings.allSatisfy { warning in
            warning.contains("double \(modifier.rawValue)")
          }, text)
      }
    }
  }

  func testEveryClashingChordWarnsInAnyWrittenOrderAndCase() {
    for entry in macOSEntries {
      guard case .chord(let chord) = entry.pattern else { continue }
      let names = chord.modifiersInMenuOrder.map(\.rawValue) + [chord.key.rawValue]
      for arrangement in permutations(of: names) {
        for written in [arrangement.joined(separator: "+"), arrangement.joined(separator: " + ")] {
          let text = written.uppercased()
          guard let configuration = configured(text) else { continue }
          XCTAssertTrue(configuration.clashes.contains(entry), text)
          XCTAssertTrue(
            configuration.warnings.contains { warning in warning.contains(entry.boundBy) }, text)
        }
      }
    }
  }

  func testOptionSpaceWarnsOfBothApplicationsThatBindIt() {
    let configuration = configured("space+option")
    XCTAssertEqual(configuration?.warnings.count, 2)
    XCTAssertEqual(
      configuration?.clashes.map(\.boundBy), ["ChatGPT", "Claude desktop quick entry"])
  }

  func testNearMissChordsDoNotWarn() {
    for text in [
      "command+shift+space", "option+shift+space", "control+option+space", "command+k",
      "option+tab", "command+option+space", "control+space", "option+return",
      "command+escape",
    ] {
      XCTAssertEqual(configured(text)?.warnings, [], text)
    }
  }

  func testWindowsHasNoTableAndSaysSoInsteadOfReportingNoClash() throws {
    XCTAssertNil(TriggerClashTable.entries(on: .windows))
    for text in ["double right-command", "option+space", "command+space", "control+f5"] {
      let configuration = try SummonTriggerConfiguration(
        configurationText: text, platform: .windows)
      XCTAssertEqual(configuration.clashCheck, .noTable(.windows), text)
      XCTAssertEqual(configuration.clashes, [], text)
      let notice = try XCTUnwrap(configuration.clashCheck.absenceNotice)
      XCTAssertEqual(configuration.warnings, [notice], text)
      XCTAssertEqual(configuration.warningsToShow(lastWarnedTriggerText: nil), [notice])
      XCTAssertEqual(
        configuration.warningsToShow(
          lastWarnedTriggerText: configuration.trigger.configurationText),
        [])
    }
  }

  func testSuggestionTheNoTableNoticeWritesThePlatformInLowerCase() throws {
    let configuration = try SummonTriggerConfiguration(
      configurationText: "option+space", platform: .windows)
    let notice = try XCTUnwrap(configuration.clashCheck.absenceNotice)
    XCTAssertTrue(notice.contains("for windows,"))
  }

  func testMacOSHasATableAndACleanCheckIsNotANotice() throws {
    let entries = try XCTUnwrap(TriggerClashTable.entries(on: TriggerPlatform.macOS))
    XCTAssertEqual(entries.count, 7)
    let configuration = try XCTUnwrap(configured("control+option+f5"))
    XCTAssertEqual(configuration.clashCheck, .checked([]))
    XCTAssertNil(configuration.clashCheck.absenceNotice)
    XCTAssertEqual(configuration.warnings, [])
  }

  func testSuggestionTheWarningDoesNotCiteTheSource() {
    // Section 13 asks only that the warning names the clash; the entry's
    // source is kept in the table but never reaches the person or the log.
    guard let configuration = configured("command+space") else { return }
    for (clash, warning) in zip(configuration.clashes, configuration.warnings) {
      XCTAssertFalse(warning.contains(clash.source))
    }
  }

  func testAClashNeverStopsARefusalNorTurnsIntoOne() {
    XCTAssertThrowsError(
      try SummonTriggerConfiguration(configurationText: "space", platform: .macOS)
    ) { error in
      XCTAssertEqual(error as? SummonTriggerRefusal, .chordWithoutModifier(.space))
    }
    for entry in macOSEntries {
      for modifier in ModifierKey.allCases {
        let trigger = SummonTrigger.doubleTap(modifier)
        if entry.matches(trigger) {
          XCTAssertNotNil(configured(trigger.configurationText))
        }
      }
    }
  }

  // MARK: modifier flags (second round)

  private func flagged(
    _ kind: KeyboardEvent.Kind, atMilliseconds milliseconds: Int, flags: Set<ModifierKey>
  ) -> KeyboardEvent {
    KeyboardEvent(kind, at: .milliseconds(milliseconds), modifiersDown: flags)
  }

  private func everySubset(of keys: [ModifierKey]) -> [Set<ModifierKey>] {
    (0..<(1 << keys.count)).map { mask in
      Set(keys.indices.filter { index in mask & (1 << index) != 0 }.map { index in keys[index] })
    }
  }

  func testAnyOtherModifierInTheFlagsOfAnyEventStopsTheSummon() {
    for watched in [ModifierKey.rightCommand, .leftShift] {
      let others = ModifierKey.allCases.filter { candidate in candidate != watched }
      for held in everySubset(of: others) where !held.isEmpty {
        for position in 0..<4 {
          var events =
            tap(watched, pressedAt: 0, releasedAt: 40)
            + tap(watched, pressedAt: 100, releasedAt: 140)
          let original = events[position]
          events[position] = KeyboardEvent(
            original.kind, at: original.timeSinceStartup,
            modifiersDown: original.modifiersDown.union(held))
          XCTAssertEqual(
            summonCount(watching: watched, for: events), 0,
            "\(watched) with \(held.map(\.rawValue).sorted()) in event \(position)")
        }
      }
    }
  }

  func testFlagsThatDisagreeWithTheEventsOwnKeyAreJudgedByTheOtherModifiersOnly() {
    // The watched key missing from its own press flags, or still present in
    // its release flags, is ignored: only other modifiers in the flags matter.
    let ownKeyMissingOrStale = [
      flagged(.modifierPressed(.rightCommand), atMilliseconds: 0, flags: []),
      flagged(.modifierReleased(.rightCommand), atMilliseconds: 40, flags: [.rightCommand]),
      flagged(.modifierPressed(.rightCommand), atMilliseconds: 100, flags: []),
      flagged(.modifierReleased(.rightCommand), atMilliseconds: 140, flags: [.rightCommand]),
    ]
    XCTAssertEqual(summonCount(watching: .rightCommand, for: ownKeyMissingOrStale), 1)

    // Another modifier's own press or release resets even when its flags are empty.
    for kind in [KeyboardEvent.Kind.modifierPressed(.leftShift), .modifierReleased(.leftShift)] {
      let events =
        tap(.rightCommand, pressedAt: 0, releasedAt: 40)
        + [flagged(kind, atMilliseconds: 60, flags: [])]
        + tap(.rightCommand, pressedAt: 100, releasedAt: 140)
      XCTAssertEqual(summonCount(watching: .rightCommand, for: events), 0, "\(kind)")
    }

    // The other side of the watched family in the flags is another modifier.
    let otherSideInFlags =
      tap(.rightCommand, pressedAt: 0, releasedAt: 40)
      + tap(.rightCommand, pressedAt: 100, releasedAt: 140, alsoHeld: [.leftCommand])
    XCTAssertEqual(summonCount(watching: .rightCommand, for: otherSideInFlags), 0)

    // A key press with empty flags still resets.
    let keyBetween =
      tap(.rightCommand, pressedAt: 0, releasedAt: 40)
      + [flagged(.keyPressed, atMilliseconds: 60, flags: [])]
      + tap(.rightCommand, pressedAt: 100, releasedAt: 140)
    XCTAssertEqual(summonCount(watching: .rightCommand, for: keyBetween), 0)
  }

  func testAModifierHeldBeforeTheDetectorStartedStopsTheSummon() {
    // Left Shift went down before the detector existed: no press was seen,
    // but every event's flags show it.
    let events =
      tap(.rightCommand, pressedAt: 0, releasedAt: 40, alsoHeld: [.leftShift])
      + tap(.rightCommand, pressedAt: 100, releasedAt: 140, alsoHeld: [.leftShift])
    XCTAssertEqual(summonCount(watching: .rightCommand, for: events), 0)
  }

  func testAModifierLetGoBeforeTheFirstTapDoesNotStopTheSummon() {
    let events =
      [released(.leftShift, atMilliseconds: 0)]
      + tap(.rightCommand, pressedAt: 50, releasedAt: 90)
      + tap(.rightCommand, pressedAt: 150, releasedAt: 190)
    XCTAssertEqual(summonCount(watching: .rightCommand, for: events), 1)
  }

  func testTheDeviceFlagMasksMatchTheIOKitHeaderAndIgnoreFamilyBits() {
    let expected: [ModifierKey: UInt] = [
      .leftControl: 0x0001, .leftShift: 0x0002, .rightShift: 0x0004, .leftCommand: 0x0008,
      .rightCommand: 0x0010, .leftOption: 0x0020, .rightOption: 0x0040, .rightControl: 0x2000,
    ]
    for modifier in ModifierKey.allCases {
      XCTAssertEqual(modifier.macOSDeviceFlagMask, expected[modifier], modifier.rawValue)
      XCTAssertEqual(
        ModifierKey.keysDown(inMacOSDeviceFlags: modifier.macOSDeviceFlagMask),
        [
          modifier
        ])
    }
    XCTAssertEqual(ModifierKey.keysDown(inMacOSDeviceFlags: 0), [])
    let everyMask = ModifierKey.allCases.reduce(UInt(0)) { combined, modifier in
      combined | modifier.macOSDeviceFlagMask
    }
    XCTAssertEqual(ModifierKey.keysDown(inMacOSDeviceFlags: everyMask), Set(ModifierKey.allCases))
    // Device independent bits: Caps Lock, Shift, Control, Option, Command,
    // numeric pad, help and function (NSEvent.ModifierFlags), plus the
    // non coalesced bit 0x100.
    let familyBits: UInt =
      (1 << 16) | (1 << 17) | (1 << 18) | (1 << 19) | (1 << 20)
      | (1 << 21) | (1 << 22) | (1 << 23) | 0x100
    XCTAssertEqual(ModifierKey.keysDown(inMacOSDeviceFlags: familyBits), [])
    XCTAssertEqual(
      ModifierKey.keysDown(inMacOSDeviceFlags: familyBits | 0x0010), [.rightCommand])
  }

  func testTheVirtualKeyCodesAreDistinctAndRoundTrip() {
    let chordCodes = ChordKey.allCases.map(\.macOSVirtualKeyCode)
    XCTAssertEqual(Set(chordCodes).count, ChordKey.allCases.count)
    let modifierCodes = Set(ModifierKey.allCases.map(\.macOSVirtualKeyCode))
    XCTAssertTrue(modifierCodes.isDisjoint(with: chordCodes))
    for key in ChordKey.allCases {
      XCTAssertEqual(ChordKey(macOSVirtualKeyCode: key.macOSVirtualKeyCode), key)
    }
    // Spot checks against the HIToolbox kVK_ constants.
    let spotChecks: [(ChordKey, UInt16)] = [
      (.letterA, 0x00), (.letterK, 0x28), (.digit0, 0x1D), (.space, 0x31), (.returnKey, 0x24),
      (.function20, 0x5A), (.grave, 0x32), (.forwardDelete, 0x75), (.upArrow, 0x7E),
    ]
    for (key, code) in spotChecks {
      XCTAssertEqual(key.macOSVirtualKeyCode, code, key.rawValue)
    }
    // Fn (0x3F), Caps Lock (0x39) and the ISO section key (0x0A) name nothing.
    for code: UInt16 in [0x3F, 0x39, 0x0A] {
      XCTAssertNil(ChordKey(macOSVirtualKeyCode: code))
      XCTAssertNil(ModifierKey(macOSVirtualKeyCode: code))
    }
  }

  func testTimestampsAtTheEdgesOfTheAttosecondRangeNeitherTrapNorMisfire() {
    let lowest = Duration(attoseconds: Int128.min)
    let highest = Duration(attoseconds: Int128.max)
    let acrossTheWholeRange = [
      event(.modifierPressed(.rightCommand), at: lowest),
      event(.modifierReleased(.rightCommand), at: lowest),
      event(.modifierPressed(.rightCommand), at: highest),
      event(.modifierReleased(.rightCommand), at: highest),
    ]
    XCTAssertEqual(summonCount(watching: .rightCommand, for: acrossTheWholeRange), 0)
    let atTheBottom = [
      event(.modifierPressed(.rightCommand), at: lowest),
      event(.modifierReleased(.rightCommand), at: lowest + .milliseconds(40)),
      event(.modifierPressed(.rightCommand), at: lowest + .milliseconds(100)),
      event(.modifierReleased(.rightCommand), at: lowest + .milliseconds(140)),
    ]
    XCTAssertEqual(summonCount(watching: .rightCommand, for: atTheBottom), 1)
    let atTheTop = [
      event(.modifierPressed(.rightCommand), at: highest - .milliseconds(140)),
      event(.modifierReleased(.rightCommand), at: highest - .milliseconds(100)),
      event(.modifierPressed(.rightCommand), at: highest - .milliseconds(40)),
      event(.modifierReleased(.rightCommand), at: highest),
    ]
    XCTAssertEqual(summonCount(watching: .rightCommand, for: atTheTop), 1)
    let straddlingZero = [
      event(.modifierPressed(.rightCommand), at: .milliseconds(-100)),
      event(.modifierReleased(.rightCommand), at: .milliseconds(-60)),
      event(.modifierPressed(.rightCommand), at: .milliseconds(250)),
      event(.modifierReleased(.rightCommand), at: .milliseconds(290)),
    ]
    XCTAssertEqual(summonCount(watching: .rightCommand, for: straddlingZero), 1)
    let straddlingZeroTooSlowly = [
      event(.modifierPressed(.rightCommand), at: .milliseconds(-100)),
      event(.modifierReleased(.rightCommand), at: .milliseconds(-60)),
      event(.modifierPressed(.rightCommand), at: .milliseconds(251)),
      event(.modifierReleased(.rightCommand), at: .milliseconds(290)),
    ]
    XCTAssertEqual(summonCount(watching: .rightCommand, for: straddlingZeroTooSlowly), 0)
  }

  // MARK: once per trigger warning (second round)

  func testTheWarningIsShownOnceForAChordHoweverItIsRewritten() {
    for written in ["option+space", "SPACE+OPTION", " space + option ", "Option+Space"] {
      guard let configuration = configured(written) else { continue }
      XCTAssertEqual(configuration.warnings.count, 2, written)
      XCTAssertEqual(
        configuration.warningsToShow(lastWarnedTriggerText: nil), configuration.warnings, written)
      XCTAssertEqual(
        configuration.warningsToShow(lastWarnedTriggerText: "option+space"), [], written)
      XCTAssertEqual(
        configuration.warningsToShow(lastWarnedTriggerText: "command+space"),
        configuration.warnings, written)
      XCTAssertEqual(
        configuration.warningsToShow(lastWarnedTriggerText: "double left-option"),
        configuration.warnings, written)
    }
    guard let doubleTap = configured("DOUBLE Right-Command") else { return }
    XCTAssertEqual(doubleTap.warningsToShow(lastWarnedTriggerText: "double right-command"), [])
    XCTAssertEqual(doubleTap.warningsToShow(lastWarnedTriggerText: "double left-command").count, 1)
  }

  func testATriggerWithoutAClashShowsNothingWhateverWasWarnedBefore() {
    guard let configuration = configured("control+option+f5") else { return }
    for lastWarned in [nil, "option+space", "control+option+f5"] {
      XCTAssertEqual(configuration.warningsToShow(lastWarnedTriggerText: lastWarned), [])
    }
  }

  func testSuggestionALastWarnedTextNotInCanonicalFormWarnsAgain() {
    // warningsToShow compares raw text with the canonical form, so an app that
    // stores the person's own spelling instead of the canonical text warns on
    // every start; parsing the stored text would make the comparison exact.
    guard let configuration = configured("option+space") else { return }
    XCTAssertEqual(
      configuration.warningsToShow(lastWarnedTriggerText: "space+option").count, 2)
    XCTAssertEqual(
      configuration.warningsToShow(lastWarnedTriggerText: "OPTION+SPACE").count, 2)
  }
}
