import Foundation
import TfiiPanelCore
import XCTest

final class ThemeAccessibilityTests: XCTestCase {
  private func thyme() throws -> Theme {
    try ThemeFixtures.loaded(ThemeFixtures.thymeFileContents()).theme
  }

  func testWithNoPreferenceTheThemeIsUnchanged() throws {
    let theme = try thyme()
    XCTAssertEqual(theme.effective(under: .none), theme)
  }

  func testIncreasedContrastTurnsTheGlowOff() throws {
    let effective = try thyme().effective(
      under: ThemeAccessibilityPreferences(increasedContrast: true, reducedTransparency: false))
    XCTAssertFalse(effective.glow.isDrawn)
    // The glow is turned off by its strength alone; its blur is left as is.
    XCTAssertEqual(effective.glow.strength, 0)
    let theme = try thyme()
    XCTAssertEqual(effective.glow.passes, theme.glow.passes)
    XCTAssertEqual(effective.glow.radius, theme.glow.radius)
  }

  func testTheOverridesChangeNothingMoreWhenAppliedTwice() throws {
    let preferences = ThemeAccessibilityPreferences(
      increasedContrast: true, reducedTransparency: true)
    let once = try thyme().effective(under: preferences)
    XCTAssertEqual(once.effective(under: preferences), once)
  }

  func testAGlowOfStrengthZeroIsNotDrawn() throws {
    let fileContents = try ThemeFixtures.thymeFileContents(replacingToken: "glow_strength", with: 0)
    XCTAssertFalse(try ThemeFixtures.loaded(fileContents).theme.glow.isDrawn)
  }

  func testReducedTransparencyTurnsTheGlowOff() throws {
    let effective = try thyme().effective(
      under: ThemeAccessibilityPreferences(increasedContrast: false, reducedTransparency: true))
    XCTAssertFalse(effective.glow.isDrawn)
  }

  func testBothPreferencesTogetherTurnTheGlowOff() throws {
    let effective = try thyme().effective(
      under: ThemeAccessibilityPreferences(increasedContrast: true, reducedTransparency: true))
    XCTAssertFalse(effective.glow.isDrawn)
  }

  func testThymeDrawsItsGlowWithoutAPreference() throws {
    XCTAssertTrue(try thyme().glow.isDrawn)
  }

  func testAHairlineOutlineIsDrawnSolidAtOneUnit() throws {
    let fileContents = try ThemeFixtures.thymeFileContents(
      replacingToken: "outline_width", with: 0.5)
    let theme = try ThemeFixtures.loaded(fileContents).theme
    let effective = theme.effective(
      under: ThemeAccessibilityPreferences(increasedContrast: true, reducedTransparency: false))
    XCTAssertEqual(effective.outline.width, .specified(ThemeOutline.minimumSolidWidth))
    XCTAssertEqual(ThemeOutline.minimumSolidWidth, 1)
  }

  func testAWiderOutlineKeepsItsWidth() throws {
    let fileContents = try ThemeFixtures.thymeFileContents(replacingToken: "outline_width", with: 3)
    let effective = try ThemeFixtures.loaded(fileContents).theme.effective(
      under: ThemeAccessibilityPreferences(increasedContrast: false, reducedTransparency: true))
    XCTAssertEqual(effective.outline.width, .specified(3))
  }

  func testASystemOutlineWidthIsLeftToThePlatform() throws {
    let system = try ThemeFixtures.loaded(ThemeFixtures.systemFileContents()).theme
    let effective = system.effective(
      under: ThemeAccessibilityPreferences(increasedContrast: true, reducedTransparency: true))
    XCTAssertEqual(effective.outline.width, .system)
  }

  func testOnlyTheGlowAndOutlineChange() throws {
    let theme = try thyme()
    var effective = theme.effective(
      under: ThemeAccessibilityPreferences(increasedContrast: true, reducedTransparency: true))
    effective.glow = theme.glow
    effective.outline = theme.outline
    XCTAssertEqual(effective, theme)
  }
}
