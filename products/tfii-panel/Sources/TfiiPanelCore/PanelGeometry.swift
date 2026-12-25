// Where the native panel's parts stand, as arithmetic on plain numbers. The
// interface measures its fonts, its notices and its table, asks here, and
// assigns the frames, so every rule of placement is tested without a window
// (TESTING.md at the root, The test pyramid).

/// A font's vertical metrics as AppKit gives them: the descender is negative.
public struct PanelFontMetrics: Equatable, Sendable {
  public var ascender: Double
  public var descender: Double
  public var leading: Double

  public init(ascender: Double, descender: Double, leading: Double) {
    self.ascender = ascender
    self.descender = descender
    self.leading = leading
  }

  /// How far past a whole unit a line may be and still not be rounded up:
  /// AppKit's metrics can be a hair above the font file's, which the drawn
  /// panel's renderer reads with the same tolerance.
  static let lineRoundingTolerance = 0.01

  /// The font's line, ascender to descender, rounded up to a whole unit.
  public var lineHeight: Double {
    (ascender - descender - Self.lineRoundingTolerance).rounded(.up)
  }
}

/// A frame in its container's units, measured from the container's bottom
/// left with y running upwards, as AppKit measures an unflipped view.
public struct PanelRectangle: Equatable, Sendable {
  public var left: Double
  public var bottom: Double
  public var width: Double
  public var height: Double

  public init(left: Double, bottom: Double, width: Double, height: Double) {
    self.left = left
    self.bottom = bottom
    self.width = width
    self.height = height
  }

  public var top: Double { bottom + height }
}

/// The native panel's geometry under one theme and its fonts.
///
/// The panel's window and a scrolled list only stand on the screen's whole
/// pixels, so the table's rows do too, or a sum of them would be cut short.
/// There are thus two heights of a row: `askedForRowHeight`, the theme's, and
/// the one the table really has, which is read back from it and passed in
/// wherever rows are placed or added up.
public struct PanelGeometry: Equatable, Sendable {
  /// Room above and below the query's line for the field's own insets.
  private static let queryFieldInsets = 4.0

  public var layout: ThemeLayout
  public var queryFont: PanelFontMetrics
  public var titleFont: PanelFontMetrics
  public var detailFont: PanelFontMetrics
  /// 0 when no glow is drawn.
  public var glowOpacity: Double
  public var glowRadius: Double

  public init(
    layout: ThemeLayout, queryFont: PanelFontMetrics, titleFont: PanelFontMetrics,
    detailFont: PanelFontMetrics, glowOpacity: Double, glowRadius: Double
  ) {
    self.layout = layout
    self.queryFont = queryFont
    self.titleFont = titleFont
    self.detailFont = detailFont
    self.glowOpacity = glowOpacity
    self.glowRadius = glowRadius
  }

  // MARK: Rows

  /// How far a row's neighbour line stands below its detail line, and so
  /// how much taller than one without neighbours that row is, as the drawn
  /// panel's renderer has it.
  public var detailLineStep: Double {
    detailFont.lineHeight
  }

  /// The height the theme asks for: as tall as the row's own lines and the
  /// same room around them (shared/theme/README.md, Row height).
  public func askedForRowHeight(hasNeighbours: Bool) -> Double {
    layout.rowPitch + (hasNeighbours ? detailLineStep : 0)
  }

  /// The height to give the table for a row: the one asked for, rounded to
  /// the whole pixels of a screen with this many to a unit. AppKit rounds a
  /// table's one `rowHeight` so, but not the heights of single rows.
  public func heightForTable(hasNeighbours: Bool, pixelsPerUnit: Double) -> Double {
    (askedForRowHeight(hasNeighbours: hasNeighbours) * pixelsPerUnit)
      .rounded(.toNearestOrAwayFromZero) / pixelsPerUnit
  }

  /// The parts of one row, in the row.
  public struct RowFrames: Equatable, Sendable {
    public var icon: PanelRectangle
    public var title: PanelRectangle
    public var detail: PanelRectangle
    /// Where the neighbours' line stands in a row that has one.
    public var neighbours: PanelRectangle
  }

  /// The lines are centred in the row as one block, as the drawn panel
  /// centres them: the title's line, the gap to the detail line's baseline,
  /// and one step more for the neighbours.
  ///
  /// `rowWidth` is the table's own too: a scroll bar that is always shown
  /// takes its width from the rows.
  public func rowFrames(
    tableRowHeight: Double, rowWidth: Double, hasNeighbours: Bool
  ) -> RowFrames {
    let textLeft = layout.paddingHorizontal + layout.iconSize + layout.iconToText
    let textWidth = max(rowWidth - textLeft - layout.paddingHorizontal, 0)
    let blockHeight =
      titleFont.lineHeight + layout.titleToContextBaseline + (hasNeighbours ? detailLineStep : 0)
    // The tops are measured down from the row's top.
    let titleTop = (tableRowHeight - blockHeight) / 2
    let detailTop =
      titleTop + titleFont.ascender + layout.titleToContextBaseline - detailFont.ascender
    func line(top: Double, height: Double) -> PanelRectangle {
      PanelRectangle(
        left: textLeft, bottom: tableRowHeight - top - height, width: textWidth, height: height)
    }
    return RowFrames(
      icon: PanelRectangle(
        left: layout.paddingHorizontal, bottom: (tableRowHeight - layout.iconSize) / 2,
        width: layout.iconSize, height: layout.iconSize),
      title: line(top: titleTop, height: titleFont.lineHeight),
      detail: line(top: detailTop, height: detailFont.lineHeight),
      neighbours: line(top: detailTop + detailLineStep, height: detailFont.lineHeight))
  }

  /// The room a text field leaves at either end of its line, kept now that
  /// the rows draw their own text.
  private static let lineInset = 2.0

  /// Where a line's text is drawn: from `left`, on the baseline, no wider
  /// than `width`.
  public struct TextPlace: Equatable, Sendable {
    public var left: Double
    public var baseline: Double
    public var width: Double
  }

  /// The text of a line whose frame is one of `rowFrames`, as a text field
  /// places it: the line's top on a whole pixel, and the baseline whole units
  /// below it.
  public func textPlace(
    inLine line: PanelRectangle, ascender: Double, pixelsPerUnit: Double
  ) -> TextPlace {
    let top = (line.top * pixelsPerUnit).rounded(.down) / pixelsPerUnit
    return TextPlace(
      left: line.left + Self.lineInset, baseline: top - ascender.rounded(),
      width: max(line.width - Self.lineInset * 2, 0))
  }

  // MARK: The panel

  /// The width between the paddings, which the query and the notices fill.
  public var innerWidth: Double {
    layout.panelWidth - layout.paddingHorizontal * 2
  }

  /// A row of the list, with the height the table really gives it.
  public struct TableRow: Equatable, Sendable {
    public var tableRowHeight: Double
    public var hasNeighbours: Bool

    public init(tableRowHeight: Double, hasNeighbours: Bool) {
      self.tableRowHeight = tableRowHeight
      self.hasNeighbours = hasNeighbours
    }
  }

  /// How far rows may pass the room for them and still fit: a sum of heights
  /// such as 65.3 can end a hair past the same product.
  private static let fitTolerance = 0.001

  /// How many rows show from the top: those that fit whole in the room of
  /// `visible_rows` rows with neighbours. The heights asked for are added up,
  /// not the table's, so the count is the same at every scale and in the
  /// drawn panel (`whole_rows_shown` in shared/rust/tfii-drawn-panel).
  public func restingRowCount(of rows: [TableRow]) -> Int {
    let room = Double(layout.visibleRows) * askedForRowHeight(hasNeighbours: true)
    var taken = 0.0
    return rows.prefix { row in
      taken += askedForRowHeight(hasNeighbours: row.hasNeighbours)
      return taken <= room + Self.fitTolerance
    }.count
  }

  /// The list is as tall as the whole rows at its top, in the heights the
  /// table's rows really have. Where one row fills it and a taller one is
  /// selected, it is as tall as that, so the selected row is always whole.
  public func listHeight(of rows: [TableRow], selectedRow: Int?) -> Double {
    let restingHeight = rows.prefix(restingRowCount(of: rows)).reduce(0) { height, row in
      height + row.tableRowHeight
    }
    guard let selectedRow, rows.indices.contains(selectedRow) else { return restingHeight }
    return max(restingHeight, rows[selectedRow].tableRowHeight)
  }

  /// The window, and the parts of the panel in it.
  public struct PanelFrames: Equatable, Sendable {
    public var windowWidth: Double
    public var windowHeight: Double
    /// The panel itself, in the window, with room around it for the glow.
    public var panel: PanelRectangle
    /// These stand in the panel, from the top down.
    public var query: PanelRectangle
    public var divider: PanelRectangle
    public var list: PanelRectangle
    public var notices: PanelRectangle
  }

  /// The list and the notices each bring the gap above them only when there
  /// is something in them.
  public func panelFrames(
    rows: [TableRow], selectedRow: Int?, noticesHeight: Double
  ) -> PanelFrames {
    let width = layout.panelWidth
    let queryHeight =
      (queryFont.ascender - queryFont.descender + queryFont.leading).rounded(.up)
      + Self.queryFieldInsets
    let listHeight = listHeight(of: rows, selectedRow: selectedRow)
    let listGap = rows.isEmpty ? 0 : layout.dividerToList
    let noticeGap = noticesHeight > 0 ? layout.dividerToList : 0
    let height =
      layout.paddingVertical * 2 + queryHeight + layout.queryToDivider + layout.dividerWidth
      + listGap + listHeight + noticeGap + noticesHeight
    let glowMargin = (glowOpacity > 0 ? glowRadius * 2 : 0).rounded(.up)

    let queryBottom = height - layout.paddingVertical - queryHeight
    let dividerBottom = queryBottom - (layout.queryToDivider + layout.dividerWidth)
    let listBottom = dividerBottom - (listGap + listHeight)
    let noticesBottom = listBottom - (noticeGap + noticesHeight)
    return PanelFrames(
      windowWidth: width + glowMargin * 2, windowHeight: height + glowMargin * 2,
      panel: PanelRectangle(left: glowMargin, bottom: glowMargin, width: width, height: height),
      query: PanelRectangle(
        left: layout.paddingHorizontal, bottom: queryBottom, width: innerWidth,
        height: queryHeight),
      divider: PanelRectangle(
        left: 0, bottom: dividerBottom, width: width, height: layout.dividerWidth),
      list: PanelRectangle(left: 0, bottom: listBottom, width: width, height: listHeight),
      notices: PanelRectangle(
        left: layout.paddingHorizontal, bottom: noticesBottom, width: innerWidth,
        height: noticesHeight))
  }
}
