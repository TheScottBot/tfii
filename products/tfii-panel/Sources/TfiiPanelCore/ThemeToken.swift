/// What a token's value may be. Bounds come from this table alone in Swift;
/// `ThemeFormatTests` keeps it equal to `shared/theme/tfii-theme.schema.json`,
/// which the Windows panel reads (datum 0.7).
public enum ThemeTokenKind: Equatable, Sendable {
  /// `#rrggbb`, or `system`.
  case colour
  /// A font family name, or `system`.
  case fontFamily
  /// A number within its bounds, and `system` where the platform has a value.
  case number(bounds: ClosedRange<Double>, acceptsSystem: Bool)
  /// A whole number within its bounds; never `system`.
  case wholeNumber(bounds: ClosedRange<Int>)
}

/// Every token of the theme format, in the order the format lists them.
public enum ThemeTokenName: String, CaseIterable, Sendable {
  case panelFill = "panel_fill"
  case primaryText = "primary_text"
  case secondaryText = "secondary_text"
  case dimText = "dim_text"
  case dividerColour = "divider_colour"
  case selectionFill = "selection_fill"
  case selectionText = "selection_text"
  case outlineColour = "outline_colour"
  case outlineWidth = "outline_width"
  case glowColour = "glow_colour"
  case glowPasses = "glow_passes"
  case glowRadius = "glow_radius"
  case glowStrength = "glow_strength"
  case cornerRadius = "corner_radius"
  case fontFamily = "font_family"
  case queryFontSize = "query_font_size"
  case titleFontSize = "title_font_size"
  case detailFontSize = "detail_font_size"
  case dividerWidth = "divider_width"
  case panelWidth = "panel_width"
  case paddingHorizontal = "padding_horizontal"
  case paddingVertical = "padding_vertical"
  case queryToDivider = "query_to_divider"
  case dividerToList = "divider_to_list"
  case rowPitch = "row_pitch"
  case titleToContextBaseline = "title_to_context_baseline"
  case iconSize = "icon_size"
  case iconToText = "icon_to_text"
  case selectionInset = "selection_inset"
  case selectionCornerRadius = "selection_corner_radius"
  case visibleRows = "visible_rows"

  public var kind: ThemeTokenKind {
    switch self {
    case .panelFill, .primaryText, .secondaryText, .dimText, .dividerColour, .selectionFill,
      .selectionText, .outlineColour, .glowColour:
      return .colour
    case .fontFamily:
      return .fontFamily
    // Under half a unit an outline vanishes at 100 percent scale, and the
    // panel always has an edge; past 8 it stops reading as an outline.
    case .outlineWidth:
      return .number(bounds: 0.5...8, acceptsSystem: true)
    // No platform draws a glow, so no glow number can be `system`. Thyme
    // blurs 3 times by 8; at most 4 passes of 16 keeps the glow's reach, and
    // so the clear margin around the panel, within 64 units. A radius under
    // one unit would spread nothing, as Thyme's own floor of one pixel says.
    case .glowPasses:
      return .wholeNumber(bounds: 1...4)
    case .glowRadius:
      return .number(bounds: 1...16, acceptsSystem: false)
    // The glow's peak alpha: 0 draws none, 1 is opaque at the peak.
    case .glowStrength:
      return .number(bounds: 0...1, acceptsSystem: false)
    // Past 48 the corners of a panel a few rows tall would meet.
    case .cornerRadius:
      return .number(bounds: 0...48, acceptsSystem: true)
    // Under 6 units nothing is legible; past 72 a single result fills the panel.
    case .queryFontSize, .titleFontSize, .detailFontSize:
      return .number(bounds: 6...72, acceptsSystem: true)
    // Layout sizes have no platform value, so every theme states its own.
    // A divider under half a unit vanishes; past 4 it reads as a bar.
    case .dividerWidth:
      return .number(bounds: 0.5...4, acceptsSystem: false)
    // From a narrow laptop panel to most of a wide display.
    case .panelWidth:
      return .number(bounds: 320...1600, acceptsSystem: false)
    // Gaps past 64 units push the results away from what they belong to.
    case .paddingHorizontal, .paddingVertical, .queryToDivider, .dividerToList, .iconToText:
      return .number(bounds: 0...64, acceptsSystem: false)
    // A row must hold at least one line of the smallest text, and no more
    // than a few lines of the largest.
    case .rowPitch:
      return .number(bounds: 12...160, acceptsSystem: false)
    case .titleToContextBaseline:
      return .number(bounds: 6...80, acceptsSystem: false)
    case .iconSize:
      return .number(bounds: 8...64, acceptsSystem: false)
    case .selectionInset, .selectionCornerRadius:
      return .number(bounds: 0...32, acceptsSystem: false)
    // At least one result is always shown; past 20 the panel outgrows a
    // laptop's display at the smallest row pitch Thyme would use.
    case .visibleRows:
      return .wholeNumber(bounds: 1...20)
    }
  }
}
