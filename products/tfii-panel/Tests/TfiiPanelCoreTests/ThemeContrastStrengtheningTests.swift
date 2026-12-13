import Foundation
import TfiiPanelCore
import XCTest

/// The System theme's platform colours made strong enough for AA by the
/// least change (IMPLEMENTATION_DEVIATIONS.md DP3, author decision of
/// 13 December 2026: stronger colours).
final class ThemeContrastStrengtheningTests: XCTestCase {
  private let white = ThemeColour(red: 0xff, green: 0xff, blue: 0xff)
  private let lightWindow = ThemeColour(red: 0xff, green: 0xff, blue: 0xff)
  private let darkWindow = ThemeColour(red: 0x1e, green: 0x1e, blue: 0x1e)
  private let systemBlueAccent = ThemeColour(red: 0x00, green: 0x7a, blue: 0xff)
  private let systemYellowAccent = ThemeColour(red: 0xff, green: 0xcc, blue: 0x00)

  /// The platform colours as macOS 27.2 resolves them in light, each
  /// translucent one composited over the window (measured 13 December 2026).
  private var lightPlatformColours: [ThemeTokenName: ThemeColour] {
    [
      .panelFill: lightWindow,
      .primaryText: ThemeColour(red: 0x27, green: 0x27, blue: 0x27),
      .secondaryText: ThemeColour(red: 0x80, green: 0x80, blue: 0x80),
      .dimText: ThemeColour(red: 0xbd, green: 0xbd, blue: 0xbd),
      .dividerColour: ThemeColour(red: 0xe6, green: 0xe6, blue: 0xe6),
      .outlineColour: ThemeColour(red: 0xe6, green: 0xe6, blue: 0xe6),
      .selectionFill: systemBlueAccent,
      .selectionText: white,
    ]
  }

  /// The same in dark.
  private var darkPlatformColours: [ThemeTokenName: ThemeColour] {
    [
      .panelFill: darkWindow,
      .primaryText: ThemeColour(red: 0xdd, green: 0xdd, blue: 0xdd),
      .secondaryText: ThemeColour(red: 0x9a, green: 0x9a, blue: 0x9a),
      .dimText: ThemeColour(red: 0x56, green: 0x56, blue: 0x56),
      .dividerColour: ThemeColour(red: 0x39, green: 0x39, blue: 0x39),
      .outlineColour: ThemeColour(red: 0x39, green: 0x39, blue: 0x39),
      .selectionFill: systemBlueAccent,
      .selectionText: white,
    ]
  }

  private let platformFontSizes: [ThemeTokenName: Double] = [
    .queryFontSize: 13, .titleFontSize: 13, .detailFontSize: 11,
  ]

  private func systemTheme() throws -> Theme {
    try ThemeFixtures.loaded(ThemeFixtures.systemFileContents()).theme
  }

  private func ratio(_ first: ThemeColour?, _ second: ThemeColour?) throws -> Double {
    ThemeContrast.ratio(between: try XCTUnwrap(first), and: try XCTUnwrap(second))
  }

  // MARK: One colour against its background

  func testAColourThatAlreadyMeetsItsRequirementIsKeptAsThePlatformGivesIt() {
    let primaryText = ThemeColour(red: 0x27, green: 0x27, blue: 0x27)
    XCTAssertEqual(
      ThemeContrastStrengthening.strengthened(primaryText, against: lightWindow, toAtLeast: 4.5),
      primaryText)
  }

  func testAColourAlreadyStrengthenedByIncreaseContrastIsKeptAsThePlatformGivesIt() {
    // With Increase Contrast on, macOS resolves a darker separator; one
    // that meets 3:1 is drawn as it is, so the setting is still followed.
    let increasedContrastSeparator = ThemeColour(red: 0x80, green: 0x80, blue: 0x80)
    XCTAssertEqual(
      ThemeContrastStrengthening.strengthened(
        increasedContrastSeparator, against: lightWindow, toAtLeast: 3),
      increasedContrastSeparator)
  }

  func testAStrengthenedColourIsTakenFiveHundredthsPastItsRequirement() {
    // So a ratio the panel draws can never be just under its requirement
    // by rounding between the colour checked and the colour painted.
    XCTAssertEqual(ThemeContrastStrengthening.marginAboveRequirement, 0.05)
  }

  func testTheLightSeparatorIsDarkenedJustEnoughToMeetThreeToOneForNonText() throws {
    let separator = ThemeColour(red: 0xe6, green: 0xe6, blue: 0xe6)
    let strengthened = ThemeContrastStrengthening.strengthened(
      separator, against: lightWindow, toAtLeast: 3)
    let strengthenedRatio = try ratio(strengthened, lightWindow)
    XCTAssertGreaterThanOrEqual(strengthenedRatio, 3 + 0.05, "the 0.05 to spare")
    XCTAssertLessThan(
      strengthenedRatio, 3 + ThemeContrastStrengthening.marginAboveRequirement + 0.1)
    XCTAssertEqual(strengthened.red, strengthened.green, "a grey stays grey")
    XCTAssertEqual(strengthened.green, strengthened.blue, "a grey stays grey")
  }

  func testTheDarkTertiaryLabelIsLightenedJustEnoughToMeetFourAndAHalfForText() throws {
    let tertiaryLabel = ThemeColour(red: 0x56, green: 0x56, blue: 0x56)
    let strengthened = ThemeContrastStrengthening.strengthened(
      tertiaryLabel, against: darkWindow, toAtLeast: 4.5)
    let strengthenedRatio = try ratio(strengthened, darkWindow)
    XCTAssertGreaterThan(strengthened.red, tertiaryLabel.red, "lightened, away from the window")
    XCTAssertGreaterThanOrEqual(strengthenedRatio, 4.5 + 0.05, "the 0.05 to spare")
    XCTAssertLessThan(
      strengthenedRatio, 4.5 + ThemeContrastStrengthening.marginAboveRequirement + 0.15)
  }

  // MARK: The selection: the accent and the text on it

  func testAnAccentThatMeetsBothItsPairsIsKeptSoTheUsersAccentIsFollowed() throws {
    let deepBlueAccent = ThemeColour(red: 0x00, green: 0x50, blue: 0xb3)
    var platformColours = lightPlatformColours
    platformColours[.selectionFill] = deepBlueAccent
    let strengthened = ThemeContrastStrengthening.strengthenedPlatformColours(
      of: try systemTheme(), platformColours: platformColours,
      platformFontSizes: platformFontSizes)
    XCTAssertEqual(strengthened[.selectionFill], deepBlueAccent)
    XCTAssertEqual(strengthened[.selectionText], white)
  }

  func testTheBlueAccentThatWhiteTextFailsOnIsDarkenedAndKeepsItsHueAndWhiteText() throws {
    // White on the system blue is 4.01:1, short of 4.5:1 for text.
    XCTAssertLessThan(try ratio(white, systemBlueAccent), 4.5)
    let strengthened = ThemeContrastStrengthening.strengthenedPlatformColours(
      of: try systemTheme(), platformColours: lightPlatformColours,
      platformFontSizes: platformFontSizes)
    let fill = try XCTUnwrap(strengthened[.selectionFill])
    XCTAssertEqual(strengthened[.selectionText], white)
    XCTAssertGreaterThanOrEqual(try ratio(white, fill), 4.5 + 0.05)
    XCTAssertGreaterThanOrEqual(try ratio(fill, lightWindow), 3 + 0.05)
    XCTAssertGreaterThan(fill.blue, fill.green, "still a blue")
    XCTAssertGreaterThan(fill.green, fill.red, "still the accent's blue")
  }

  func testAYellowAccentThatWouldFailInDarkIsDarkenedUntilBothPairsMeetAA() throws {
    var platformColours = darkPlatformColours
    platformColours[.selectionFill] = systemYellowAccent
    XCTAssertLessThan(try ratio(white, systemYellowAccent), 4.5, "white on yellow fails")
    let strengthened = ThemeContrastStrengthening.strengthenedPlatformColours(
      of: try systemTheme(), platformColours: platformColours,
      platformFontSizes: platformFontSizes)
    let fill = try XCTUnwrap(strengthened[.selectionFill])
    let text = try XCTUnwrap(strengthened[.selectionText])
    XCTAssertGreaterThanOrEqual(try ratio(text, fill), 4.5 + 0.05)
    XCTAssertGreaterThanOrEqual(try ratio(fill, darkWindow), 3 + 0.05)
    XCTAssertGreaterThanOrEqual(fill.red, fill.green, "still the accent's yellow")
    XCTAssertGreaterThan(fill.green, fill.blue, "still the accent's yellow")
  }

  func testAnAccentNoShadeOfWhichMeetsBothPairsFallsBackToPrimaryTextOnThePanelColour() throws {
    // On a mid grey window no shade of the accent is both 3:1 from the
    // window and 4.5:1 from white text, so the selection inverts instead.
    let midGreyWindow = ThemeColour(red: 0x3c, green: 0x3c, blue: 0x3c)
    var platformColours = darkPlatformColours
    platformColours[.panelFill] = midGreyWindow
    platformColours[.primaryText] = white
    let strengthened = ThemeContrastStrengthening.strengthenedPlatformColours(
      of: try systemTheme(), platformColours: platformColours,
      platformFontSizes: platformFontSizes)
    XCTAssertEqual(strengthened[.selectionFill], white)
    XCTAssertEqual(strengthened[.selectionText], midGreyWindow)
    XCTAssertGreaterThanOrEqual(
      try ratio(strengthened[.selectionText], strengthened[.selectionFill]), 4.5)
    XCTAssertGreaterThanOrEqual(try ratio(strengthened[.selectionFill], midGreyWindow), 3)
  }

  // MARK: The whole System theme

  func testTheSystemThemeMeetsAAInLightOnceStrengthened() throws {
    let system = try systemTheme()
    let before = ThemeContrast.check(
      system, platformColours: lightPlatformColours, platformFontSizes: platformFontSizes)
    XCTAssertEqual(
      before.warnings.map(\.foreground),
      [.secondaryText, .dimText, .selectionText, .outlineColour, .dividerColour])
    let strengthened = ThemeContrastStrengthening.strengthenedPlatformColours(
      of: system, platformColours: lightPlatformColours, platformFontSizes: platformFontSizes)
    let after = ThemeContrast.check(
      system, platformColours: strengthened, platformFontSizes: platformFontSizes)
    XCTAssertEqual(after.warnings.map(\.description), [])
    XCTAssertEqual(after.skipped, [])
    XCTAssertEqual(strengthened[.panelFill], lightWindow, "the window is never changed")
    XCTAssertEqual(strengthened[.primaryText], lightPlatformColours[.primaryText])
  }

  func testTheSystemThemeMeetsAAInDarkOnceStrengthened() throws {
    let system = try systemTheme()
    let before = ThemeContrast.check(
      system, platformColours: darkPlatformColours, platformFontSizes: platformFontSizes)
    XCTAssertEqual(
      before.warnings.map(\.foreground),
      [.dimText, .selectionText, .outlineColour, .dividerColour])
    let strengthened = ThemeContrastStrengthening.strengthenedPlatformColours(
      of: system, platformColours: darkPlatformColours, platformFontSizes: platformFontSizes)
    let after = ThemeContrast.check(
      system, platformColours: strengthened, platformFontSizes: platformFontSizes)
    XCTAssertEqual(after.warnings.map(\.description), [])
    XCTAssertEqual(strengthened[.panelFill], darkWindow, "the window is never changed")
    XCTAssertEqual(strengthened[.secondaryText], darkPlatformColours[.secondaryText])
  }

  func testAThemesOwnColourIsNeverChangedEvenWhenItFallsShort() throws {
    // A user theme's own colours are its author's choice, applied with a
    // warning (section 13); only `system` colours are strengthened.
    let faintGrey = ThemeColour(red: 0xee, green: 0xee, blue: 0xee)
    let fileContents = try ThemeFixtures.fileContents(
      ThemeFixtures.systemFileContents(), replacingToken: "divider_colour", with: "#eeeeee")
    var document = try XCTUnwrap(
      JSONSerialization.jsonObject(with: fileContents) as? [String: Any])
    document["name"] = ThemeFixtures.userThemeName
    let userTheme = try ThemeFixtures.loaded(ThemeFixtures.encoded(document)).theme
    let strengthened = ThemeContrastStrengthening.strengthenedPlatformColours(
      of: userTheme, platformColours: lightPlatformColours, platformFontSizes: platformFontSizes)
    XCTAssertNil(strengthened[.dividerColour])
    let report = ThemeContrast.check(
      userTheme, platformColours: strengthened, platformFontSizes: platformFontSizes)
    XCTAssertEqual(report.warnings.map(\.foreground), [.dividerColour])
    XCTAssertEqual(userTheme.dividerColour, .specified(faintGrey))
  }
}
