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
/// AppKit rounds the row height a table is given to the screen's whole
/// pixels, so there are two row heights: `askedForRowHeight`, which is only
/// ever given to the table, and the table's own, which is read back from it
/// and passed in as `tableRowHeight` wherever rows are placed or counted.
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
  /// what it adds to the theme's `row_pitch`, as the drawn panel's renderer
  /// has it.
  public var detailLineStep: Double {
    detailFont.lineHeight
  }

  /// The row height to give the table, with neighbours or without
  /// (shared/theme/README.md, Row height). Never the height of a row on the
  /// screen: that is the table's own.
  public var askedForRowHeight: Double {
    layout.rowPitch + detailLineStep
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
  public func rowFrames(tableRowHeight: Double, hasNeighbours: Bool) -> RowFrames {
    let textLeft = layout.paddingHorizontal + layout.iconSize + layout.iconToText
    let textWidth = max(layout.panelWidth - textLeft - layout.paddingHorizontal, 0)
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

  // MARK: The panel

  /// The width between the paddings, which the query and the notices fill.
  public var innerWidth: Double {
    layout.panelWidth - layout.paddingHorizontal * 2
  }

  public func visibleRowCount(resultCount: Int) -> Int {
    min(resultCount, layout.visibleRows)
  }

  /// The list shows whole rows, so it is measured by the height the table's
  /// rows really have.
  public func listHeight(tableRowHeight: Double, resultCount: Int) -> Double {
    Double(visibleRowCount(resultCount: resultCount)) * tableRowHeight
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
    tableRowHeight: Double, resultCount: Int, noticesHeight: Double
  ) -> PanelFrames {
    let width = layout.panelWidth
    let queryHeight =
      (queryFont.ascender - queryFont.descender + queryFont.leading).rounded(.up)
      + Self.queryFieldInsets
    let listHeight = listHeight(tableRowHeight: tableRowHeight, resultCount: resultCount)
    let listGap = visibleRowCount(resultCount: resultCount) > 0 ? layout.dividerToList : 0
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
