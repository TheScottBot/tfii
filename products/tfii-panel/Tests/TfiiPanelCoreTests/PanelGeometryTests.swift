import Foundation
import TfiiPanelCore
import XCTest

/// The native panel's placement rules, with no window. What only AppKit
/// knows is given as numbers: its font metrics as it reports them.
/// `PanelWindowTests` holds the real table and views to the same geometry.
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

  private static let scales = [1.0, 2, 3]

  /// Rows with neighbours where the pattern says so, each as tall as a table
  /// makes it at the scale.
  private func rows(
    _ neighbours: [Bool], of geometry: PanelGeometry, scale: Double
  ) -> [PanelGeometry.TableRow] {
    neighbours.map { hasNeighbours in
      PanelGeometry.TableRow(
        tableRowHeight: geometry.heightForTable(
          hasNeighbours: hasNeighbours, pixelsPerUnit: scale),
        hasNeighbours: hasNeighbours)
    }
  }

  // MARK: Rows

  func testTheListIsAsTallAsTheTablesWholeRowsAtEveryScale() throws {
    var geometry = try Self.thyme()
    geometry.layout.visibleRows = 6
    var roundedHeights = 0
    for askedFor in [65.5, 65.3, 65.76, 65.25, 53, 31.01, 178.99] {
      geometry.layout.rowPitch = askedFor - geometry.detailLineStep
      XCTAssertEqual(
        geometry.askedForRowHeight(hasNeighbours: true), askedFor, accuracy: 1e-9)
      for scale in Self.scales {
        let tableRowHeight = geometry.heightForTable(hasNeighbours: true, pixelsPerUnit: scale)
        XCTAssertEqual(tableRowHeight, askedFor, accuracy: 0.5 / scale + 1e-9)
        XCTAssertEqual((tableRowHeight * scale).rounded(), tableRowHeight * scale, accuracy: 1e-9)
        roundedHeights += tableRowHeight == askedFor ? 0 : 1
        for resultCount in 0...9 {
          let rows = rows(
            Array(repeating: true, count: resultCount), of: geometry, scale: scale)
          let listHeight = geometry.listHeight(of: rows, selectedRow: 0)
          XCTAssertEqual(
            listHeight / tableRowHeight, Double(min(resultCount, 6)), accuracy: 1e-9,
            "\(askedFor) at \(scale)")
          XCTAssertEqual(
            geometry.panelFrames(rows: rows, selectedRow: 0, noticesHeight: 0).list.height,
            listHeight)
        }
      }
    }
    XCTAssertGreaterThan(roundedHeights, 12, "the heights must be ones a screen rounds")
  }

  /// Every order of rows with and without neighbours in lists of up to ten:
  /// the list ends where a row does, holds as many as fit, and is never
  /// shorter than the selected row.
  func testAListOfMixedRowsEndsWhereARowDoes() throws {
    var geometry = try Self.thyme()
    for visibleRows in [1, 2, 5] {
      geometry.layout.visibleRows = visibleRows
      let room = Double(visibleRows) * geometry.askedForRowHeight(hasNeighbours: true)
      for resultCount in 1...10 {
        for pattern in 0..<(1 << resultCount) {
          let neighbours = (0..<resultCount).map { row in pattern >> row & 1 == 1 }
          let rows = rows(neighbours, of: geometry, scale: 1)
          let restingCount = geometry.restingRowCount(of: rows)
          let asked = neighbours.map(geometry.askedForRowHeight)
          XCTAssertLessThanOrEqual(asked.prefix(restingCount).reduce(0, +), room)
          if restingCount < resultCount {
            XCTAssertGreaterThan(asked.prefix(restingCount + 1).reduce(0, +), room)
          }
          let ends = rows.prefix(restingCount).map(\.tableRowHeight).reduce(0, +)
          XCTAssertEqual(geometry.listHeight(of: rows, selectedRow: 0), ends)
          XCTAssertEqual(geometry.listHeight(of: rows, selectedRow: nil), ends)
          for (selected, row) in rows.enumerated() {
            let listHeight = geometry.listHeight(of: rows, selectedRow: selected)
            XCTAssertEqual(listHeight, max(ends, row.tableRowHeight))
            if visibleRows > 1 { XCTAssertEqual(listHeight, ends) }
          }
        }
      }
    }
  }

  /// The counts `rows.rs` in the drawn panel's renderer is tested with.
  func testAsManyRowsShowAtRestAsInTheDrawnPanel() throws {
    let geometry = try Self.thyme()
    let two = false
    let three = true
    for (neighbours, count) in [
      ([], 0), ([two, two, two], 3), (Array(repeating: three, count: 9), 5),
      (Array(repeating: two, count: 9), 6), ([two, two, three, three, three, two], 5),
      ([two, two, two, two, three, three], 5), ([two, two, two, two, two, three], 6),
    ] {
      XCTAssertEqual(
        geometry.restingRowCount(of: rows(neighbours, of: geometry, scale: 1)), count,
        "\(neighbours)")
    }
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
      for row in Self.scales.flatMap({ scale in
        rows([false, true], of: geometry, scale: scale)
      }) {
        let rowHeight = row.tableRowHeight
        let frames = geometry.rowFrames(
          tableRowHeight: rowHeight, rowWidth: layout.panelWidth,
          hasNeighbours: row.hasNeighbours)
        let blockBottom =
          frames.title.bottom - layout.titleToContextBaseline
          - (row.hasNeighbours ? geometry.detailLineStep : 0)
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

  /// From a row's last line to the next row's title there is one gap,
  /// whichever of the two have neighbours, but for the half pixels of
  /// AppKit's rounding (T37).
  func testTheGapBetweenAnyTwoRowsIsTheSame() throws {
    for (name, geometry) in try Self.themesToTheExtremes.get() {
      for scale in Self.scales {
        let shown = rows([false, true], of: geometry, scale: scale).map { row in
          (
            row,
            geometry.rowFrames(
              tableRowHeight: row.tableRowHeight, rowWidth: geometry.layout.panelWidth,
              hasNeighbours: row.hasNeighbours)
          )
        }
        let gaps = shown.flatMap { above, aboveFrames in
          shown.map { below, belowFrames in
            (above.hasNeighbours ? aboveFrames.neighbours : aboveFrames.detail).bottom
              + below.tableRowHeight - belowFrames.title.top
          }
        }
        for gap in gaps {
          XCTAssertEqual(gap, gaps[0], accuracy: 1 / scale, "\(name) at \(scale)")
        }
      }
    }
  }

  func testARowsTextFillsTheWidthTheIconLeaves() throws {
    for (name, geometry) in try Self.themesToTheExtremes.get() {
      let layout = geometry.layout
      // The panel's width, and what a scroll bar of 17 always shown leaves.
      for rowWidth in [layout.panelWidth, layout.panelWidth - 17] {
        let frames = geometry.rowFrames(tableRowHeight: 80, rowWidth: rowWidth, hasNeighbours: true)
        XCTAssertEqual(frames.icon.left, layout.paddingHorizontal, name)
        XCTAssertEqual(frames.icon.width, layout.iconSize, name)
        XCTAssertEqual(frames.icon.height, layout.iconSize, name)
        for line in [frames.title, frames.detail, frames.neighbours] {
          XCTAssertEqual(
            line.left, frames.icon.left + layout.iconSize + layout.iconToText, accuracy: 1e-9, name)
          XCTAssertGreaterThan(line.width, 0, name)
          XCTAssertEqual(
            line.left + line.width, rowWidth - layout.paddingHorizontal, accuracy: 1e-9, name)
        }
      }
    }
    XCTAssertEqual(
      try Self.thyme().rowFrames(tableRowHeight: 61, rowWidth: 60, hasNeighbours: false)
        .title.width, 0, "a width is never negative")
  }

  /// A theme may ask for lines too large for its rows, so only the built in
  /// themes promise this.
  func testABuiltInThemesLinesStandInTheRowAndNeverOverlap() throws {
    for geometry in [try Self.thyme(), try Self.system()] {
      for scale in Self.scales {
        for row in rows([false, true], of: geometry, scale: scale) {
          let frames = geometry.rowFrames(
            tableRowHeight: row.tableRowHeight, rowWidth: 640, hasNeighbours: row.hasNeighbours)
          XCTAssertLessThanOrEqual(frames.title.top, row.tableRowHeight)
          XCTAssertGreaterThanOrEqual(frames.title.bottom, frames.detail.top)
          XCTAssertGreaterThanOrEqual(frames.detail.bottom, 0)
          if row.hasNeighbours {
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
      for scale in Self.scales {
        for resultCount in [0, 1, layout.visibleRows, layout.visibleRows + 3] {
          let rows = rows(
            (0..<resultCount).map { row in row.isMultiple(of: 3) }, of: geometry, scale: scale)
          for noticesHeight in [0, 17, 90.5] {
            let frames = geometry.panelFrames(
              rows: rows, selectedRow: nil, noticesHeight: noticesHeight)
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
      let frames = geometry.panelFrames(
        rows: rows([false, true], of: geometry, scale: 1), selectedRow: 0, noticesHeight: 17)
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
      let frames = geometry.panelFrames(
        rows: rows([false], of: geometry, scale: 1), selectedRow: 0, noticesHeight: 0)
      XCTAssertEqual(frames.panel.left, margin)
      XCTAssertEqual(frames.panel.bottom, margin)
      XCTAssertEqual(frames.windowWidth, frames.panel.width + margin * 2)
      XCTAssertEqual(frames.windowHeight, frames.panel.height + margin * 2)
    }
  }

  // MARK: Expected numbers

  func testThymesNumbers() throws {
    let geometry = try Self.thyme()
    XCTAssertEqual(geometry.askedForRowHeight(hasNeighbours: false), 60.5)
    XCTAssertEqual(geometry.askedForRowHeight(hasNeighbours: true), 79.5)
    let nineTabs = Array(repeating: true, count: 9)
    // At 100% a row with neighbours is 80, at 200% the 79.5 asked for.
    let atOneHundred = geometry.panelFrames(
      rows: rows(nineTabs, of: geometry, scale: 1), selectedRow: 0, noticesHeight: 0)
    XCTAssertEqual(atOneHundred.list.height, 400)
    XCTAssertEqual(atOneHundred.panel.height, 540)
    XCTAssertEqual(atOneHundred.windowHeight, 572)
    XCTAssertEqual(atOneHundred.windowWidth, 672)
    let atTwoHundred = geometry.panelFrames(
      rows: rows(nineTabs, of: geometry, scale: 2), selectedRow: 0, noticesHeight: 0)
    XCTAssertEqual(atTwoHundred.list.height, 397.5)
    XCTAssertEqual(atTwoHundred.panel.height, 537.5)
    XCTAssertEqual(
      atTwoHundred.query, PanelRectangle(left: 27, bottom: 479.5, width: 586, height: 28))
    let nineWindows = geometry.panelFrames(
      rows: rows(nineTabs.map { _ in false }, of: geometry, scale: 2), selectedRow: 0,
      noticesHeight: 0)
    XCTAssertEqual(nineWindows.list.height, 363)
    let empty = geometry.panelFrames(rows: [], selectedRow: nil, noticesHeight: 0)
    XCTAssertEqual(empty.panel.height, 114)

    let threeLines = geometry.rowFrames(tableRowHeight: 80, rowWidth: 640, hasNeighbours: true)
    XCTAssertEqual(threeLines.title, PanelRectangle(left: 53, bottom: 48, width: 560, height: 23))
    XCTAssertEqual(threeLines.icon, PanelRectangle(left: 27, bottom: 32, width: 16, height: 16))
    let twoLines = geometry.rowFrames(tableRowHeight: 61, rowWidth: 640, hasNeighbours: false)
    XCTAssertEqual(twoLines.title.bottom, 29)
  }

  /// Where a text field of the same frame put its text: 2 units in from each
  /// end, from a whole pixel at the top.
  func testALinesTextStandsWhereATextFieldPutsIt() throws {
    let geometry = try Self.system()
    let line = PanelRectangle(left: 53, bottom: 29.25, width: 100, height: 16)
    let atOneHundred = geometry.textPlace(inLine: line, ascender: 11.6, pixelsPerUnit: 1)
    XCTAssertEqual(
      [atOneHundred.left, atOneHundred.baseline, atOneHundred.width], [55, 33, 96])
    let atTwoHundred = geometry.textPlace(
      inLine: PanelRectangle(left: 53, bottom: 29.75, width: 100, height: 16), ascender: 11.4,
      pixelsPerUnit: 2)
    XCTAssertEqual(atTwoHundred.baseline, 34.5, "a half unit is a whole pixel at 200%")
    let narrow = geometry.textPlace(
      inLine: PanelRectangle(left: 0, bottom: 0, width: 3, height: 16), ascender: 11,
      pixelsPerUnit: 1)
    XCTAssertEqual(narrow.width, 0, "never less than nothing")
  }

  /// 5 rows of 66 in place of 6 of 53, which made it 381 (WORK_TRACKER.md,
  /// T33 and T37).
  func testTheSystemThemesNativePanelIs393UnitsTall() throws {
    let geometry = try Self.system()
    XCTAssertEqual(geometry.askedForRowHeight(hasNeighbours: false), 53)
    XCTAssertEqual(geometry.askedForRowHeight(hasNeighbours: true), 66)
    let frames = geometry.panelFrames(
      rows: rows(Array(repeating: true, count: 6), of: geometry, scale: 1), selectedRow: 0,
      noticesHeight: 0)
    XCTAssertEqual(frames.panel.height, 393)
    XCTAssertEqual(frames.windowHeight, 393, "the system theme has no glow")
  }
}
