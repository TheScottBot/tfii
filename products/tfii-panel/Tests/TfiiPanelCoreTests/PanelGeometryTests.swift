import Foundation
import TfiiPanelCore
import XCTest

/// The native panel's placement rules, with no window. What only AppKit
/// knows is given as numbers: its font metrics as it reports them, and its
/// rounding of a row height by `heightInTable`. `PanelWindowTests` holds the
/// real table and views to the same geometry.
final class PanelGeometryTests: XCTestCase {
  /// A font's metrics for a size of one, as AppKit gives them on macOS 27.2.
  private struct FontShape {
    let ascender: Double
    let descender: Double

    static let jetBrainsMono = FontShape(
      ascender: 18.360076904296875 / 18, descender: -5.400054931640625 / 18)
    static let macOSSystem = FontShape(ascender: 0.966796875, descender: -0.2109375)

    func metrics(size: Double) -> PanelFontMetrics {
      PanelFontMetrics(ascender: ascender * size, descender: descender * size, leading: 0)
    }
  }

  private static func geometry(
    of theme: Theme, font: FontShape = .jetBrainsMono, systemSizes: (Double, Double, Double)
  ) -> PanelGeometry {
    func metrics(_ setting: ThemeSetting<Double>, system: Double) -> PanelFontMetrics {
      guard case .specified(let size) = setting else { return font.metrics(size: system) }
      return font.metrics(size: size)
    }
    return PanelGeometry(
      layout: theme.layout, queryFont: metrics(theme.fonts.querySize, system: systemSizes.0),
      titleFont: metrics(theme.fonts.titleSize, system: systemSizes.1),
      detailFont: metrics(theme.fonts.detailSize, system: systemSizes.2),
      glowOpacity: theme.glow.strength, glowRadius: theme.glow.radius)
  }

  private static func thyme() throws -> PanelGeometry {
    geometry(
      of: try ThemeFixtures.loaded(ThemeFixtures.thymeFileContents()).theme,
      systemSizes: (0, 0, 0))
  }

  private static func system() throws -> PanelGeometry {
    geometry(
      of: try ThemeFixtures.loaded(ThemeFixtures.systemFileContents()).theme,
      font: .macOSSystem, systemSizes: (13, 13, 11))
  }

  /// The tokens the geometry reads, each at one end of what the format allows.
  private static let geometryTokens: [ThemeTokenName] = [
    .glowRadius, .glowStrength, .queryFontSize, .titleFontSize, .detailFontSize, .dividerWidth,
    .panelWidth, .paddingHorizontal, .paddingVertical, .queryToDivider, .dividerToList,
    .rowPitch, .titleToContextBaseline, .iconSize, .iconToText, .visibleRows,
  ]

  private static func bound(of tokenName: ThemeTokenName, highest: Bool) throws -> Any {
    switch tokenName.kind {
    case .number(let bounds, _): return highest ? bounds.upperBound : bounds.lowerBound
    case .wholeNumber(let bounds): return highest ? bounds.upperBound : bounds.lowerBound
    case .colour, .fontFamily: throw XCTSkip("\(tokenName) is no number")
    }
  }

  /// Both built in themes, every token at its lowest, every token at its
  /// highest, and each of those with one token at its other end, all through
  /// the theme loader, so each is a theme a user could write.
  private static func makeThemesToTheExtremes() throws -> [(name: String, geometry: PanelGeometry)]
  {
    var geometries = [("Thyme", try thyme()), ("System", try system())]
    for highest in [false, true] {
      var fileContents = try ThemeFixtures.thymeFileContents()
      for tokenName in geometryTokens {
        fileContents = try ThemeFixtures.fileContents(
          fileContents, replacingToken: tokenName.rawValue,
          with: bound(of: tokenName, highest: highest))
      }
      let name = highest ? "highest" : "lowest"
      geometries.append(
        (name, geometry(of: try ThemeFixtures.loaded(fileContents).theme, systemSizes: (0, 0, 0))))
      for tokenName in geometryTokens {
        let oneChanged = try ThemeFixtures.fileContents(
          fileContents, replacingToken: tokenName.rawValue,
          with: bound(of: tokenName, highest: !highest))
        geometries.append(
          (
            "\(name) but \(tokenName.rawValue)",
            geometry(of: try ThemeFixtures.loaded(oneChanged).theme, systemSizes: (0, 0, 0))
          ))
      }
    }
    return geometries
  }

  /// Made once, since loading them takes longer than every check of them.
  private static let themesToTheExtremes = Result { try makeThemesToTheExtremes() }

  /// The height a table has once AppKit has rounded the one it was given to
  /// the screen's pixels.
  private func heightInTable(_ askedFor: Double, scale: Double) -> Double {
    (askedFor * scale).rounded() / scale
  }

  /// The heights the geometry's rows have at 100%, 200% and 300%.
  private func tableRowHeights(of geometry: PanelGeometry) -> [Double] {
    [1, 2, 3].map { scale in heightInTable(geometry.askedForRowHeight, scale: scale) }
  }

  // MARK: Rows

  func testTheListIsAWholeNumberOfTheTablesRowsAtEveryScale() throws {
    var geometry = try Self.thyme()
    var roundedHeights = 0
    for askedFor in [65.5, 65.3, 65.76, 65.25, 53, 31.01, 178.99] {
      geometry.layout.rowPitch = askedFor - geometry.detailLineStep
      XCTAssertEqual(geometry.askedForRowHeight, askedFor, accuracy: 1e-9)
      for scale in [1.0, 2, 3] {
        let tableRowHeight = heightInTable(askedFor, scale: scale)
        roundedHeights += tableRowHeight == askedFor ? 0 : 1
        for resultCount in 0...(geometry.layout.visibleRows + 3) {
          let shownRows = min(resultCount, 6)
          let listHeight = geometry.listHeight(
            tableRowHeight: tableRowHeight, resultCount: resultCount)
          XCTAssertEqual(
            listHeight / tableRowHeight, Double(shownRows), accuracy: 1e-9,
            "\(askedFor) at \(scale)")
          XCTAssertEqual(
            geometry.panelFrames(
              tableRowHeight: tableRowHeight, resultCount: resultCount, noticesHeight: 0
            ).list.height, listHeight)
        }
      }
    }
    XCTAssertGreaterThan(roundedHeights, 12, "the heights must be ones a screen rounds")
  }

  /// AppKit's line for JetBrains Mono at 25 and 50 is a hair above these
  /// whole numbers, where the font file has them exactly.
  func testALineAHairPastAWholeUnitIsNotRoundedUp() {
    let font = FontShape.jetBrainsMono
    XCTAssertGreaterThan(font.metrics(size: 25).ascender - font.metrics(size: 25).descender, 33)
    XCTAssertEqual(font.metrics(size: 25).lineHeight, 33)
    XCTAssertEqual(font.metrics(size: 50).lineHeight, 66)
    XCTAssertEqual(font.metrics(size: 14).lineHeight, 19)
    XCTAssertEqual(
      PanelFontMetrics(ascender: 25.02, descender: -8, leading: 5).lineHeight, 34,
      "past the tolerance it is, and the leading is no part of the line")
  }

  func testARowsLinesAreCentredAsOneBlockWithItsIcon() throws {
    for (name, geometry) in try Self.themesToTheExtremes.get() {
      let layout = geometry.layout
      for rowHeight in tableRowHeights(of: geometry) {
        for hasNeighbours in [false, true] {
          let frames = geometry.rowFrames(tableRowHeight: rowHeight, hasNeighbours: hasNeighbours)
          let blockBottom =
            frames.title.bottom - layout.titleToContextBaseline
            - (hasNeighbours ? geometry.detailLineStep : 0)
          XCTAssertEqual(rowHeight - frames.title.top, blockBottom, accuracy: 1e-9, name)
          XCTAssertEqual(
            (frames.title.top - geometry.titleFont.ascender)
              - (frames.detail.top - geometry.detailFont.ascender),
            layout.titleToContextBaseline, accuracy: 1e-9, name)
          XCTAssertEqual(frames.neighbours.top, frames.detail.bottom, accuracy: 1e-9, name)
          XCTAssertEqual(rowHeight - frames.icon.top, frames.icon.bottom, accuracy: 1e-9, name)
        }
      }
    }
  }

  func testARowsTextFillsTheWidthTheIconLeaves() throws {
    for (name, geometry) in try Self.themesToTheExtremes.get() {
      let layout = geometry.layout
      let frames = geometry.rowFrames(
        tableRowHeight: geometry.askedForRowHeight, hasNeighbours: true)
      XCTAssertEqual(frames.icon.left, layout.paddingHorizontal, name)
      XCTAssertEqual(frames.icon.width, layout.iconSize, name)
      XCTAssertEqual(frames.icon.height, layout.iconSize, name)
      for line in [frames.title, frames.detail, frames.neighbours] {
        XCTAssertEqual(
          line.left, frames.icon.left + layout.iconSize + layout.iconToText, accuracy: 1e-9, name)
        XCTAssertGreaterThan(line.width, 0, name)
        XCTAssertEqual(
          line.left + line.width, layout.panelWidth - layout.paddingHorizontal, accuracy: 1e-9,
          name)
      }
    }
    var narrow = try Self.thyme()
    narrow.layout.panelWidth = 60
    XCTAssertEqual(
      narrow.rowFrames(tableRowHeight: 66, hasNeighbours: false).title.width, 0,
      "a width is never negative")
  }

  /// A theme may ask for lines too large for its rows, so only the built in
  /// themes promise this.
  func testABuiltInThemesLinesStandInTheRowAndNeverOverlap() throws {
    for geometry in [try Self.thyme(), try Self.system()] {
      for rowHeight in tableRowHeights(of: geometry) {
        for hasNeighbours in [false, true] {
          let frames = geometry.rowFrames(tableRowHeight: rowHeight, hasNeighbours: hasNeighbours)
          XCTAssertLessThanOrEqual(frames.title.top, rowHeight)
          XCTAssertGreaterThanOrEqual(frames.title.bottom, frames.detail.top)
          XCTAssertGreaterThanOrEqual(frames.detail.bottom, 0)
          if hasNeighbours {
            XCTAssertGreaterThanOrEqual(frames.neighbours.bottom, 0)
          }
        }
      }
    }
  }

  // MARK: The panel

  func testThePartsStandUnderOneAnotherAndFillThePanel() throws {
    for (name, geometry) in try Self.themesToTheExtremes.get() {
      let layout = geometry.layout
      for rowHeight in tableRowHeights(of: geometry) {
        for resultCount in [0, 1, layout.visibleRows, layout.visibleRows + 3] {
          for noticesHeight in [0, 17, 90.5] {
            let frames = geometry.panelFrames(
              tableRowHeight: rowHeight, resultCount: resultCount, noticesHeight: noticesHeight)
            let listGap = resultCount > 0 ? layout.dividerToList : 0
            let noticeGap = noticesHeight > 0 ? layout.dividerToList : 0
            // From the top down, each gap is what stands between two parts,
            // so together they are the panel's height and none overlap.
            XCTAssertEqual(
              frames.panel.height - frames.query.top, layout.paddingVertical, accuracy: 1e-9, name)
            XCTAssertEqual(
              frames.query.bottom - frames.divider.top, layout.queryToDivider, accuracy: 1e-9, name)
            XCTAssertEqual(frames.divider.height, layout.dividerWidth, name)
            XCTAssertEqual(
              frames.divider.bottom - frames.list.top, listGap, accuracy: 1e-9, name)
            XCTAssertEqual(
              frames.list.bottom - frames.notices.top, noticeGap, accuracy: 1e-9, name)
            XCTAssertEqual(frames.notices.height, noticesHeight, name)
            XCTAssertEqual(
              frames.notices.bottom, layout.paddingVertical, accuracy: 1e-9, name)
          }
        }
      }
    }
  }

  func testThePartsSpanThePanelOrStandBetweenItsPaddings() throws {
    for (name, geometry) in try Self.themesToTheExtremes.get() {
      let layout = geometry.layout
      let frames = geometry.panelFrames(tableRowHeight: 66, resultCount: 2, noticesHeight: 17)
      XCTAssertEqual(frames.panel.width, layout.panelWidth, name)
      for part in [frames.divider, frames.list] {
        XCTAssertEqual(part.left, 0, name)
        XCTAssertEqual(part.width, layout.panelWidth, name)
      }
      for part in [frames.query, frames.notices] {
        XCTAssertEqual(part.left, layout.paddingHorizontal, name)
        XCTAssertEqual(part.width, geometry.innerWidth, name)
        XCTAssertEqual(
          part.left + part.width, layout.panelWidth - layout.paddingHorizontal, accuracy: 1e-9,
          name)
      }
    }
  }

  func testTheWindowLeavesWholeUnitsOfRoomForAGlowThatIsDrawn() throws {
    var geometry = try Self.thyme()
    for (opacity, radius, margin) in [(0.4, 8.0, 16.0), (0.4, 7.3, 15), (1, 16, 32), (0, 8, 0)] {
      geometry.glowOpacity = opacity
      geometry.glowRadius = radius
      let frames = geometry.panelFrames(tableRowHeight: 66, resultCount: 3, noticesHeight: 0)
      XCTAssertEqual(frames.panel.left, margin)
      XCTAssertEqual(frames.panel.bottom, margin)
      XCTAssertEqual(frames.windowWidth, frames.panel.width + margin * 2)
      XCTAssertEqual(frames.windowHeight, frames.panel.height + margin * 2)
    }
  }

  // MARK: Expected numbers

  func testThymesNumbers() throws {
    let geometry = try Self.thyme()
    XCTAssertEqual(geometry.askedForRowHeight, 65.5)
    // At 100% a row is 66, at 200% the 65.5 asked for.
    let atOneHundred = geometry.panelFrames(tableRowHeight: 66, resultCount: 9, noticesHeight: 0)
    XCTAssertEqual(atOneHundred.list.height, 396)
    XCTAssertEqual(atOneHundred.panel.height, 536)
    XCTAssertEqual(atOneHundred.windowHeight, 568)
    XCTAssertEqual(atOneHundred.windowWidth, 672)
    let atTwoHundred = geometry.panelFrames(tableRowHeight: 65.5, resultCount: 9, noticesHeight: 0)
    XCTAssertEqual(atTwoHundred.list.height, 393)
    XCTAssertEqual(atTwoHundred.panel.height, 533)
    XCTAssertEqual(
      atTwoHundred.query, PanelRectangle(left: 27, bottom: 475, width: 586, height: 28))
    let empty = geometry.panelFrames(tableRowHeight: 65.5, resultCount: 0, noticesHeight: 0)
    XCTAssertEqual(empty.panel.height, 114)

    let threeLines = geometry.rowFrames(tableRowHeight: 66, hasNeighbours: true)
    XCTAssertEqual(threeLines.title, PanelRectangle(left: 53, bottom: 41, width: 560, height: 23))
    XCTAssertEqual(threeLines.icon, PanelRectangle(left: 27, bottom: 25, width: 16, height: 16))
    let twoLines = geometry.rowFrames(tableRowHeight: 66, hasNeighbours: false)
    XCTAssertEqual(twoLines.title.bottom, 31.5)
  }

  /// The height WORK_TRACKER.md records for T33.
  func testTheSystemThemesNativePanelIs381UnitsTall() throws {
    let geometry = try Self.system()
    XCTAssertEqual(geometry.askedForRowHeight, 53)
    let frames = geometry.panelFrames(tableRowHeight: 53, resultCount: 6, noticesHeight: 0)
    XCTAssertEqual(frames.panel.height, 381)
    XCTAssertEqual(frames.windowHeight, 381, "the system theme has no glow")
  }
}
