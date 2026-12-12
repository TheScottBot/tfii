// The clash table (WF5): configuration warns, naming the clash, on every
// trigger the table holds, and still accepts it.

import XCTest

@testable import TfiiPanelCore

final class TriggerClashTableTests: XCTestCase {
  private func configured(_ text: String, file: StaticString = #filePath, line: UInt = #line)
    -> SummonTriggerConfiguration?
  {
    do {
      return try SummonTriggerConfiguration(configurationText: text, platform: .macOS)
    } catch {
      XCTFail("\(text) refused: \(error)", file: file, line: line)
      return nil
    }
  }

  /// Every trigger an entry covers: both sides of a double tapped family, or
  /// the one chord.
  private func triggers(coveredBy entry: TriggerClash) -> [SummonTrigger] {
    switch entry.pattern {
    case .doubleTapOfEitherSide(let family):
      ModifierKey.allCases.filter { modifier in modifier.family == family }
        .map(SummonTrigger.doubleTap)
    case .chord(let chord):
      [.chord(chord)]
    }
  }

  func testTheMacOSTableHoldsEveryClashThePlanRecordLists() throws {
    let entries = (TriggerClashTable.entries(on: .macOS) ?? [])
    let spotlight = try KeyChord(modifiers: [.command], key: .space)
    let optionSpace = try KeyChord(modifiers: [.option], key: .space)
    let expected: [(TriggerClashPattern, String)] = [
      (.doubleTapOfEitherSide(.option), "Claude desktop"),
      (.doubleTapOfEitherSide(.shift), "JetBrains"),
      (.doubleTapOfEitherSide(.control), "JetBrains"),
      (.doubleTapOfEitherSide(.command), "Siri"),
      (.chord(spotlight), "Spotlight"),
      (.chord(optionSpace), "ChatGPT"),
      (.chord(optionSpace), "Claude desktop"),
    ]
    for (pattern, boundBy) in expected {
      XCTAssertTrue(
        entries.contains { entry in entry.pattern == pattern && entry.boundBy.contains(boundBy) },
        "\(pattern) bound by \(boundBy)")
    }
    XCTAssertEqual(entries.count, expected.count)
  }

  func testEveryEntryNotesItsSource() {
    for entry in (TriggerClashTable.entries(on: .macOS) ?? []) {
      XCTAssertFalse(entry.boundBy.isEmpty)
      XCTAssertFalse(entry.howBound.isEmpty, entry.boundBy)
      XCTAssertFalse(entry.source.isEmpty, entry.boundBy)
    }
  }

  func testEveryTriggerInTheTableWarnsNamingTheClashAndIsAccepted() {
    for entry in (TriggerClashTable.entries(on: .macOS) ?? []) {
      for trigger in triggers(coveredBy: entry) {
        let text = trigger.configurationText
        guard let configuration = configured(text) else { continue }
        XCTAssertEqual(configuration.trigger, trigger)
        XCTAssertTrue(configuration.clashes.contains(entry), "\(text) \(entry.boundBy)")
        XCTAssertTrue(
          configuration.warnings.contains { warning in
            warning.contains(entry.boundBy) && warning.contains(text)
          }, "\(text): \(configuration.warnings)")
      }
    }
  }

  func testNamedClashesWarn() {
    XCTAssertTrue(configured("double right-option")?.warnings.first?.contains("Claude") == true)
    XCTAssertTrue(configured("double left-shift")?.warnings.first?.contains("JetBrains") == true)
    XCTAssertTrue(configured("command+space")?.warnings.first?.contains("Spotlight") == true)
    XCTAssertEqual(configured("option+space")?.warnings.count, 2)
  }

  func testTheStandardTriggerWarnsOfTheOptionalSiriDoubleTap() {
    let configuration = configured(SummonTrigger.standard.configurationText)
    XCTAssertEqual(configuration?.trigger, .standard)
    XCTAssertEqual(
      configuration?.clashes.map(\.boundBy).contains { name in name.contains("Siri") }, true)
  }

  func testATriggerOutsideTheTableGivesNoWarning() {
    for text in ["control+option+k", "shift+command+space", "option+shift+space", "command+s"] {
      XCTAssertEqual(configured(text)?.warnings, [], text)
    }
  }

  func testEveryClashHasOneWarning() {
    for text in ["option+space", "double right-command", "double left-control"] {
      let configuration = configured(text)
      XCTAssertEqual(configuration?.warnings.count, configuration?.clashes.count, text)
    }
  }

  func testAnUnparseableTriggerIsStillRefusedByConfiguration() {
    XCTAssertThrowsError(
      try SummonTriggerConfiguration(configurationText: "space", platform: .macOS)
    ) {
      error in
      XCTAssertEqual(error as? SummonTriggerRefusal, .chordWithoutModifier(.space))
    }
  }

  // MARK: platforms without a table

  func testAPlatformWithNoTableSaysSoRatherThanReportingNoClash() throws {
    XCTAssertNil(TriggerClashTable.entries(on: .windows))
    let check = TriggerClashTable.clashes(of: .standard, on: .windows)
    XCTAssertEqual(check, .noTable(.windows))
    let notice = try XCTUnwrap(check.absenceNotice)
    XCTAssertTrue(notice.contains("windows") || notice.contains("Windows"), notice)

    let configuration = try SummonTriggerConfiguration(
      configurationText: "command+space", platform: .windows)
    XCTAssertEqual(configuration.clashCheck, .noTable(.windows))
    XCTAssertEqual(configuration.clashes, [])
    XCTAssertEqual(configuration.warnings, [notice])
  }

  func testTheMacOSTableIsChecked() {
    XCTAssertNotNil(TriggerClashTable.entries(on: .macOS))
    guard case .checked(let found) = TriggerClashTable.clashes(of: .standard, on: .macOS) else {
      return XCTFail("macOS has a table")
    }
    XCTAssertEqual(found.count, 1)
    XCTAssertNil(TriggerClashTable.clashes(of: .standard, on: .macOS).absenceNotice)
  }

  // MARK: once per trigger

  func testWarningsAreShownOnceAndAgainOnlyWhenTheTriggerChanges() throws {
    let configuration = try XCTUnwrap(configured("command+space"))
    XCTAssertEqual(configuration.warningsToShow(lastWarnedTriggerText: nil), configuration.warnings)
    XCTAssertEqual(configuration.warningsToShow(lastWarnedTriggerText: "command+space"), [])
    XCTAssertEqual(
      configuration.warningsToShow(lastWarnedTriggerText: "option+space"), configuration.warnings)
    // The comparison is on the canonical text, so a rewritten order is the same trigger.
    let reordered = try XCTUnwrap(configured("Space + Command"))
    XCTAssertEqual(reordered.warningsToShow(lastWarnedTriggerText: "command+space"), [])
    let quiet = try XCTUnwrap(configured("control+option+k"))
    XCTAssertEqual(quiet.warningsToShow(lastWarnedTriggerText: nil), [])
  }
}
