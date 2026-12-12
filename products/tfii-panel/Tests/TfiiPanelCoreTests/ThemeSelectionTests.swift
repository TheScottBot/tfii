import Foundation
import TfiiPanelCore
import XCTest

final class ThemeSelectionTests: XCTestCase {
  func testARefusedThemeLeavesTheLastGoodThemeInUse() throws {
    var selection = try ThemeSelection(
      startingWith: ThemeFixtures.loaded(ThemeFixtures.thymeFileContents()))
    let malformed = try ThemeFixtures.thymeFileContents(removingToken: "panel_fill")

    let outcome = selection.offer(fileContents: malformed)

    guard case .refused(let refusal) = outcome else {
      return XCTFail("expected a refusal, got \(outcome)")
    }
    XCTAssertEqual(refusal.field, "tokens.panel_fill")
    XCTAssertEqual(selection.current.theme.name, "Thyme")
  }

  func testAGoodThemeReplacesTheCurrentOne() throws {
    var selection = try ThemeSelection(
      startingWith: ThemeFixtures.loaded(ThemeFixtures.thymeFileContents()))

    let outcome = selection.offer(fileContents: try ThemeFixtures.userThemeFileContents())

    guard case .applied(let loadedTheme) = outcome else {
      return XCTFail("expected the theme to apply, got \(outcome)")
    }
    XCTAssertEqual(loadedTheme.theme.name, ThemeFixtures.userThemeName)
    XCTAssertEqual(selection.current.theme.name, ThemeFixtures.userThemeName)
  }

  func testAnOfferedFileIsAUserThemeAndMayNotTakeABuiltInName() throws {
    var selection = try ThemeSelection(
      startingWith: ThemeFixtures.loaded(ThemeFixtures.thymeFileContents()))

    let outcome = selection.offer(fileContents: try ThemeFixtures.systemFileContents())

    guard case .refused(let refusal) = outcome else {
      return XCTFail("expected a refusal, got \(outcome)")
    }
    XCTAssertEqual(refusal.category, .builtInName)
    XCTAssertEqual(selection.current.theme.name, "Thyme")
  }

  func testABuiltInThemeIsSelectedDirectly() throws {
    var selection = try ThemeSelection(
      startingWith: ThemeFixtures.loaded(ThemeFixtures.thymeFileContents()))
    let system = try ThemeFixtures.loaded(ThemeFixtures.systemFileContents())

    selection.selectBuiltIn(system)

    XCTAssertEqual(selection.current, system)
  }

  func testAThemeFileIsOfferedByURL() throws {
    var selection = try ThemeSelection(
      startingWith: ThemeFixtures.loaded(ThemeFixtures.thymeFileContents()))
    let fileURL = FileManager.default.temporaryDirectory.appendingPathComponent(
      "tfii-theme-\(UUID().uuidString).json")
    try ThemeFixtures.userThemeFileContents().write(to: fileURL)
    defer { try? FileManager.default.removeItem(at: fileURL) }

    guard case .applied = selection.offer(themeFileAt: fileURL) else {
      return XCTFail("expected the theme to apply")
    }
    XCTAssertEqual(selection.current.theme.name, ThemeFixtures.userThemeName)
  }

  func testALowContrastThemeIsAppliedWithItsWarnings() throws {
    var selection = try ThemeSelection(
      startingWith: ThemeFixtures.loaded(ThemeFixtures.systemFileContents()))
    let lowContrast = try ThemeFixtures.userThemeFileContents(
      replacingToken: "secondary_text", with: "#202020")

    let outcome = selection.offer(fileContents: lowContrast)

    guard case .applied(let loadedTheme) = outcome else {
      return XCTFail("expected the theme to apply, got \(outcome)")
    }
    XCTAssertEqual(loadedTheme.warnings.map(\.foreground), [.secondaryText])
    XCTAssertEqual(selection.current.warnings.map(\.foreground), [.secondaryText])
  }

  func testAfterARefusalTheNextGoodThemeStillApplies() throws {
    var selection = try ThemeSelection(
      startingWith: ThemeFixtures.loaded(ThemeFixtures.systemFileContents()))
    _ = selection.offer(fileContents: Data("{".utf8))
    XCTAssertEqual(selection.current.theme.name, "System")

    _ = selection.offer(fileContents: try ThemeFixtures.userThemeFileContents())

    XCTAssertEqual(selection.current.theme.name, ThemeFixtures.userThemeName)
  }
}
