import Foundation
import TfiiPanelCore
import XCTest

final class ThemeContrastTests: XCTestCase {
  private let black = ThemeColour(red: 0, green: 0, blue: 0)
  private let white = ThemeColour(red: 0xff, green: 0xff, blue: 0xff)

  // MARK: WCAG 2.x arithmetic, against known examples

  func testRelativeLuminanceOfBlackAndWhite() {
    XCTAssertEqual(ThemeContrast.relativeLuminance(of: black), 0, accuracy: 1e-12)
    XCTAssertEqual(ThemeContrast.relativeLuminance(of: white), 1, accuracy: 1e-12)
  }

  func testRelativeLuminanceOfThePrimaries() {
    // WCAG 2.x weights each linear channel by 0.2126, 0.7152 and 0.0722.
    XCTAssertEqual(
      ThemeContrast.relativeLuminance(of: ThemeColour(red: 0xff, green: 0, blue: 0)), 0.2126,
      accuracy: 1e-12)
    XCTAssertEqual(
      ThemeContrast.relativeLuminance(of: ThemeColour(red: 0, green: 0xff, blue: 0)), 0.7152,
      accuracy: 1e-12)
    XCTAssertEqual(
      ThemeContrast.relativeLuminance(of: ThemeColour(red: 0, green: 0, blue: 0xff)), 0.0722,
      accuracy: 1e-12)
  }

  func testRelativeLuminanceUsesTheLinearSegmentForDarkChannels() {
    // 0x0a is 10 / 255 = 0.0392, at or below 0.04045, so it divides by 12.92.
    let darkGrey = ThemeColour(red: 0x0a, green: 0x0a, blue: 0x0a)
    XCTAssertEqual(
      ThemeContrast.relativeLuminance(of: darkGrey), (10.0 / 255.0) / 12.92, accuracy: 1e-12)
  }

  func testBlackOnWhiteIsTwentyOneToOne() {
    XCTAssertEqual(ThemeContrast.ratio(between: black, and: white), 21, accuracy: 1e-9)
  }

  func testTheRatioIsTheSameEitherWayRound() {
    XCTAssertEqual(ThemeContrast.ratio(between: white, and: black), 21, accuracy: 1e-9)
  }

  func testAColourOnItselfIsOneToOne() {
    XCTAssertEqual(ThemeContrast.ratio(between: white, and: white), 1, accuracy: 1e-12)
  }

  func testTheGreysEitherSideOfFourAndAHalfToOne() {
    // The well known pair: #767676 on white just passes AA, #777777 just fails.
    let passingGrey = ThemeColour(red: 0x76, green: 0x76, blue: 0x76)
    let failingGrey = ThemeColour(red: 0x77, green: 0x77, blue: 0x77)
    XCTAssertEqual(ThemeContrast.ratio(between: passingGrey, and: white), 4.54, accuracy: 0.005)
    XCTAssertEqual(ThemeContrast.ratio(between: failingGrey, and: white), 4.48, accuracy: 0.005)
  }

  func testTheRequirementsAreWCAGLevelAA() {
    XCTAssertEqual(ThemeContrastRequirement.normalText.minimumRatio, 4.5)
    XCTAssertEqual(ThemeContrastRequirement.largeText.minimumRatio, 3)
    XCTAssertEqual(ThemeContrastRequirement.nonText.minimumRatio, 3)
    // 18 point at regular weight is 24 CSS pixels, and one design unit is one pixel.
    XCTAssertEqual(ThemeContrast.largeTextMinimumSize, 24)
  }

  // MARK: The pairs

  func testEveryTextAndFillPairIsChecked() {
    let pairs = ThemeContrast.pairs.map { pair in
      "\(pair.foreground.rawValue) on \(pair.background.rawValue)"
    }
    XCTAssertEqual(
      pairs,
      [
        "primary_text on panel_fill",
        "secondary_text on panel_fill",
        "dim_text on panel_fill",
        "selection_text on selection_fill",
        "outline_colour on panel_fill",
        "divider_colour on panel_fill",
        "selection_fill on panel_fill",
      ])
  }

  // MARK: Built in themes

  func testThymeMeetsLevelAAForEveryPair() throws {
    let report = try ThemeFixtures.loaded(ThemeFixtures.thymeFileContents()).contrast
    XCTAssertEqual(report.findings.count, ThemeContrast.pairs.count)
    XCTAssertEqual(report.warnings, [])
    XCTAssertEqual(report.skipped, [])
    for finding in report.findings {
      guard case .meets(let ratio) = finding.verdict else {
        XCTFail(finding.description)
        continue
      }
      XCTAssertGreaterThanOrEqual(ratio, finding.requirement.minimumRatio, finding.description)
    }
  }

  func testThymesRatiosAreTheOnesRecorded() throws {
    let report = try ThemeFixtures.loaded(ThemeFixtures.thymeFileContents()).contrast
    let ratios = report.findings.map { finding -> String in
      guard case .meets(let ratio) = finding.verdict else {
        return "not met"
      }
      return String(format: "%.2f", ratio)
    }
    // Recorded in the Plan record; a change to Thyme's colours changes these.
    XCTAssertEqual(ratios, ["9.32", "8.04", "7.09", "9.32", "9.75", "8.25", "9.32"])
    XCTAssertEqual(
      report.findings.map(\.requirement),
      [.normalText, .normalText, .normalText, .normalText, .nonText, .nonText, .nonText])
  }

  func testSystemSkipsEveryPairAndSaysSo() throws {
    let report = try ThemeFixtures.loaded(ThemeFixtures.systemFileContents()).contrast
    XCTAssertEqual(report.warnings, [])
    XCTAssertEqual(report.skipped.count, ThemeContrast.pairs.count)
    for finding in report.skipped {
      XCTAssertEqual(finding.verdict, .skippedForSystemValue)
      XCTAssertTrue(finding.description.contains("system"), finding.description)
    }
  }

  func testAPairWithOneSystemSideIsSkipped() throws {
    let fileContents = try ThemeFixtures.thymeFileContents(
      replacingToken: "panel_fill", with: "system")
    let report = try ThemeFixtures.loaded(fileContents).contrast
    let skippedPairs = report.skipped.map(\.background)
    XCTAssertEqual(skippedPairs.count, 6)
    XCTAssertTrue(skippedPairs.allSatisfy { background in background == .panelFill })
    // selection_text on selection_fill has no system side, so it is still checked.
    XCTAssertEqual(report.findings.count - report.skipped.count, 1)
  }

  // MARK: The System theme, once the platform's values are known

  /// A dark appearance: light label colours on a dark window, and dark text
  /// on a light blue accent, which meets AA where white on a deep blue
  /// accent can fall short as non text against the window.
  private static let darkPlatformColours: [ThemeTokenName: ThemeColour] = [
    .panelFill: ThemeColour(red: 0x1e, green: 0x1e, blue: 0x1e),
    .primaryText: ThemeColour(red: 0xff, green: 0xff, blue: 0xff),
    .secondaryText: ThemeColour(red: 0xb3, green: 0xb3, blue: 0xb3),
    .dimText: ThemeColour(red: 0x9a, green: 0x9a, blue: 0x9a),
    .dividerColour: ThemeColour(red: 0x70, green: 0x70, blue: 0x70),
    .selectionFill: ThemeColour(red: 0x6c, green: 0xb4, blue: 0xff),
    .selectionText: ThemeColour(red: 0x00, green: 0x00, blue: 0x00),
    .outlineColour: ThemeColour(red: 0x70, green: 0x70, blue: 0x70),
    .glowColour: ThemeColour(red: 0x00, green: 0x00, blue: 0x00),
  ]

  private static let platformFontSizes: [ThemeTokenName: Double] = [
    .queryFontSize: 18, .titleFontSize: 13, .detailFontSize: 11,
  ]

  func testSystemIsCheckedOnceThePlatformsValuesAreKnown() throws {
    let system = try ThemeFixtures.loaded(ThemeFixtures.systemFileContents()).theme
    let report = ThemeContrast.check(
      system, platformColours: Self.darkPlatformColours,
      platformFontSizes: Self.platformFontSizes)
    XCTAssertEqual(report.skipped, [])
    XCTAssertEqual(report.findings.count, ThemeContrast.pairs.count)
    XCTAssertEqual(report.warnings, [], report.warnings.map(\.description).joined(separator: "; "))
  }

  func testAPoorPlatformValueWarnsNamingThePair() throws {
    let system = try ThemeFixtures.loaded(ThemeFixtures.systemFileContents()).theme
    var colours = Self.darkPlatformColours
    colours[.dimText] = ThemeColour(red: 0x40, green: 0x40, blue: 0x40)
    let report = ThemeContrast.check(
      system, platformColours: colours, platformFontSizes: Self.platformFontSizes)
    XCTAssertEqual(report.warnings.map(\.foreground), [.dimText])
    XCTAssertTrue(report.warnings.first?.description.contains("dim_text on panel_fill") ?? false)
  }

  func testAPlatformValueNotSuppliedStaysSkipped() throws {
    let system = try ThemeFixtures.loaded(ThemeFixtures.systemFileContents()).theme
    var colours = Self.darkPlatformColours
    colours.removeValue(forKey: .selectionFill)
    let report = ThemeContrast.check(
      system, platformColours: colours, platformFontSizes: Self.platformFontSizes)
    XCTAssertEqual(
      report.skipped.map { finding in
        "\(finding.foreground.rawValue) on \(finding.background.rawValue)"
      },
      ["selection_text on selection_fill", "selection_fill on panel_fill"])
  }

  func testAThemesOwnValuesAreNeverReplacedByThePlatforms() throws {
    let thyme = try ThemeFixtures.loaded(ThemeFixtures.thymeFileContents()).theme
    let report = ThemeContrast.check(
      thyme, platformColours: Self.darkPlatformColours,
      platformFontSizes: Self.platformFontSizes)
    XCTAssertEqual(report, ThemeContrast.check(thyme))
  }

  // MARK: User themes

  func testALowContrastUserThemeLoadsWithAWarningNamingThePairAndRatio() throws {
    // #303030 on Thyme's panel fill is about 1.4:1.
    let fileContents = try ThemeFixtures.thymeFileContents(
      replacingToken: "dim_text", with: "#303030")
    let loadedTheme = try ThemeFixtures.loaded(fileContents)
    XCTAssertEqual(loadedTheme.warnings.count, 1)
    let warning = try XCTUnwrap(loadedTheme.warnings.first)
    XCTAssertEqual(warning.foreground, .dimText)
    XCTAssertEqual(warning.background, .panelFill)
    XCTAssertEqual(warning.requirement, .normalText)
    guard case .below(let ratio) = warning.verdict else {
      return XCTFail(warning.description)
    }
    XCTAssertLessThan(ratio, 4.5)
    XCTAssertTrue(warning.description.contains("dim_text"), warning.description)
    XCTAssertTrue(warning.description.contains("panel_fill"), warning.description)
    XCTAssertEqual(ratio, 1.401, accuracy: 0.0005)
    XCTAssertTrue(warning.description.contains("1.40:1"), warning.description)
    XCTAssertTrue(warning.description.contains("4.5:1"), warning.description)
  }

  func testAWarningCutsItsRatioRatherThanRoundingItUp() throws {
    // #777777 on white is 4.478:1. Rounded, a ratio just under 4.5 would read
    // as 4.50:1 and seem to pass, so a warning cuts to two places instead.
    let fileContents = try ThemeFixtures.thymeFileContents(
      replacingToken: "panel_fill", with: "#ffffff")
    let greyFileContents = try ThemeFixtures.fileContents(
      fileContents, replacingToken: "secondary_text", with: "#777777")
    let warnings = try ThemeFixtures.loaded(greyFileContents).warnings
    let secondaryWarning = try XCTUnwrap(
      warnings.first { warning in warning.foreground == .secondaryText })
    XCTAssertTrue(secondaryWarning.description.contains("4.47:1"), secondaryWarning.description)
  }

  func testLowContrastOutlineAndSelectionWarnAsNonText() throws {
    var fileContents = try ThemeFixtures.thymeFileContents(
      replacingToken: "outline_colour", with: "#202020")
    fileContents = try ThemeFixtures.fileContents(
      fileContents, replacingToken: "selection_fill", with: "#202020")
    fileContents = try ThemeFixtures.fileContents(
      fileContents, replacingToken: "selection_text", with: "#ffffff")
    let warnings = try ThemeFixtures.loaded(fileContents).warnings
    XCTAssertEqual(
      warnings.map { warning in "\(warning.foreground.rawValue) on \(warning.background.rawValue)"
      },
      ["outline_colour on panel_fill", "selection_fill on panel_fill"])
    XCTAssertTrue(warnings.allSatisfy { warning in warning.requirement == .nonText })
  }

  func testTextDrawnOnlyAtLargeSizesNeedsThreeToOne() throws {
    // #6a6a6a on Thyme's panel fill is about 3.5:1: enough for large text only.
    var fileContents = try ThemeFixtures.thymeFileContents(
      replacingToken: "primary_text", with: "#6a6a6a")
    fileContents = try ThemeFixtures.fileContents(
      fileContents, replacingToken: "query_font_size", with: 24)
    fileContents = try ThemeFixtures.fileContents(
      fileContents, replacingToken: "title_font_size", with: 30)
    let loadedTheme = try ThemeFixtures.loaded(fileContents)
    let primaryFinding = try XCTUnwrap(
      loadedTheme.contrast.findings.first { finding in finding.foreground == .primaryText })
    XCTAssertEqual(primaryFinding.requirement, .largeText)
    XCTAssertEqual(loadedTheme.warnings, [])
  }

  func testTextDrawnAtAnyNormalSizeNeedsFourAndAHalfToOne() throws {
    var fileContents = try ThemeFixtures.thymeFileContents(
      replacingToken: "primary_text", with: "#6a6a6a")
    fileContents = try ThemeFixtures.fileContents(
      fileContents, replacingToken: "query_font_size", with: 24)
    fileContents = try ThemeFixtures.fileContents(
      fileContents, replacingToken: "title_font_size", with: 23.5)
    let warnings = try ThemeFixtures.loaded(fileContents).warnings
    XCTAssertEqual(warnings.map(\.foreground), [.primaryText])
    XCTAssertEqual(warnings.map(\.requirement), [.normalText])
  }

  func testASystemFontSizeCountsAsNormalText() throws {
    var fileContents = try ThemeFixtures.thymeFileContents(
      replacingToken: "primary_text", with: "#6a6a6a")
    fileContents = try ThemeFixtures.fileContents(
      fileContents, replacingToken: "query_font_size", with: 30)
    fileContents = try ThemeFixtures.fileContents(
      fileContents, replacingToken: "title_font_size", with: "system")
    let warnings = try ThemeFixtures.loaded(fileContents).warnings
    XCTAssertEqual(warnings.map(\.requirement), [.normalText])
  }

}
