/// A token's value: the theme's own, or the platform's, resolved by the panel
/// at run time because only the panel knows the system's appearance.
public enum ThemeSetting<Value: Equatable & Sendable>: Equatable, Sendable {
  case system
  case specified(Value)
}

public struct ThemeOutline: Equatable, Sendable {
  /// The narrowest outline drawn while the system asks for increased contrast
  /// or reduced transparency, so the panel's edge never depends on the glow.
  public static let minimumSolidWidth = 1.0

  public var colour: ThemeSetting<ThemeColour>
  public var width: ThemeSetting<Double>

  public init(colour: ThemeSetting<ThemeColour>, width: ThemeSetting<Double>) {
    self.colour = colour
    self.width = width
  }
}

/// The glow as Thyme draws it (shared/theme/README.md): the panel's shape,
/// blurred by `passes` box blurs of `radius`, painted in `colour` with
/// `strength` as its peak alpha.
public struct ThemeGlow: Equatable, Sendable {
  public var colour: ThemeSetting<ThemeColour>
  public var passes: Int
  public var radius: Double
  public var strength: Double

  public init(colour: ThemeSetting<ThemeColour>, passes: Int, radius: Double, strength: Double) {
    self.colour = colour
    self.passes = passes
    self.radius = radius
    self.strength = strength
  }

  /// How far beyond the panel's edge the glow reaches: each pass spreads it
  /// by exactly its radius, so every pixel beyond is fully transparent, and
  /// the panel keeps this margin clear around itself. Setting it keeps the
  /// pass count and sets the radius to match.
  public var reach: Double {
    Double(passes) * radius
  }

  public var isDrawn: Bool {
    strength > 0 && passes > 0 && radius > 0
  }
}

/// Every size the panel's layout needs, so none is written in its code
/// (section 13). Each is one token of shared/theme/README.md.
public struct ThemeLayout: Equatable, Sendable {
  public var dividerWidth: Double
  public var panelWidth: Double
  public var paddingHorizontal: Double
  public var paddingVertical: Double
  public var queryToDivider: Double
  public var dividerToList: Double
  public var rowPitch: Double
  public var titleToContextBaseline: Double
  public var iconSize: Double
  public var iconToText: Double
  public var selectionInset: Double
  public var selectionCornerRadius: Double
  public var visibleRows: Int

  public init(
    dividerWidth: Double, panelWidth: Double, paddingHorizontal: Double,
    paddingVertical: Double, queryToDivider: Double, dividerToList: Double, rowPitch: Double,
    titleToContextBaseline: Double, iconSize: Double, iconToText: Double,
    selectionInset: Double, selectionCornerRadius: Double, visibleRows: Int
  ) {
    self.dividerWidth = dividerWidth
    self.panelWidth = panelWidth
    self.paddingHorizontal = paddingHorizontal
    self.paddingVertical = paddingVertical
    self.queryToDivider = queryToDivider
    self.dividerToList = dividerToList
    self.rowPitch = rowPitch
    self.titleToContextBaseline = titleToContextBaseline
    self.iconSize = iconSize
    self.iconToText = iconToText
    self.selectionInset = selectionInset
    self.selectionCornerRadius = selectionCornerRadius
    self.visibleRows = visibleRows
  }
}

public struct ThemeFonts: Equatable, Sendable {
  public var family: ThemeSetting<String>
  public var querySize: ThemeSetting<Double>
  public var titleSize: ThemeSetting<Double>
  public var detailSize: ThemeSetting<Double>

  public init(
    family: ThemeSetting<String>,
    querySize: ThemeSetting<Double>,
    titleSize: ThemeSetting<Double>,
    detailSize: ThemeSetting<Double>
  ) {
    self.family = family
    self.querySize = querySize
    self.titleSize = titleSize
    self.detailSize = detailSize
  }
}

/// The panel's look, as plain values with no AppKit (section 13). Each
/// property is one token of `shared/theme/README.md`.
public struct Theme: Equatable, Sendable {
  /// Long enough for any theme name a menu can show in full.
  public static let maximumNameCharacters = 64
  /// A note is one line saying where a value came from, not documentation.
  public static let maximumNoteCharacters = 256
  /// Longer than any installed family name; a longer one is not a font.
  public static let maximumFontFamilyCharacters = 128

  public var name: String
  public var panelFill: ThemeSetting<ThemeColour>
  public var primaryText: ThemeSetting<ThemeColour>
  public var secondaryText: ThemeSetting<ThemeColour>
  public var dimText: ThemeSetting<ThemeColour>
  public var dividerColour: ThemeSetting<ThemeColour>
  public var selectionFill: ThemeSetting<ThemeColour>
  public var selectionText: ThemeSetting<ThemeColour>
  public var outline: ThemeOutline
  public var glow: ThemeGlow
  public var cornerRadius: ThemeSetting<Double>
  public var fonts: ThemeFonts
  public var layout: ThemeLayout

  public init(
    name: String,
    panelFill: ThemeSetting<ThemeColour>,
    primaryText: ThemeSetting<ThemeColour>,
    secondaryText: ThemeSetting<ThemeColour>,
    dimText: ThemeSetting<ThemeColour>,
    dividerColour: ThemeSetting<ThemeColour>,
    selectionFill: ThemeSetting<ThemeColour>,
    selectionText: ThemeSetting<ThemeColour>,
    outline: ThemeOutline,
    glow: ThemeGlow,
    cornerRadius: ThemeSetting<Double>,
    fonts: ThemeFonts,
    layout: ThemeLayout
  ) {
    self.name = name
    self.panelFill = panelFill
    self.primaryText = primaryText
    self.secondaryText = secondaryText
    self.dimText = dimText
    self.dividerColour = dividerColour
    self.selectionFill = selectionFill
    self.selectionText = selectionText
    self.outline = outline
    self.glow = glow
    self.cornerRadius = cornerRadius
    self.fonts = fonts
    self.layout = layout
  }

  /// The colour a colour token holds, or nil for a token that is no colour.
  public func colour(of tokenName: ThemeTokenName) -> ThemeSetting<ThemeColour>? {
    switch tokenName {
    case .panelFill: return panelFill
    case .primaryText: return primaryText
    case .secondaryText: return secondaryText
    case .dimText: return dimText
    case .dividerColour: return dividerColour
    case .selectionFill: return selectionFill
    case .selectionText: return selectionText
    case .outlineColour: return outline.colour
    case .glowColour: return glow.colour
    default:
      return nil
    }
  }

  /// The theme with each `system` colour and font size replaced by the
  /// platform's value, where the panel supplies one; a theme's own values
  /// are never replaced. For the contrast check at run time.
  public func resolvingSystemValues(
    colours: [ThemeTokenName: ThemeColour], fontSizes: [ThemeTokenName: Double]
  ) -> Theme {
    func resolved(_ setting: ThemeSetting<ThemeColour>, _ tokenName: ThemeTokenName)
      -> ThemeSetting<ThemeColour>
    {
      guard setting == .system, let colour = colours[tokenName] else { return setting }
      return .specified(colour)
    }
    func resolved(_ setting: ThemeSetting<Double>, _ tokenName: ThemeTokenName)
      -> ThemeSetting<Double>
    {
      guard setting == .system, let size = fontSizes[tokenName] else { return setting }
      return .specified(size)
    }
    var resolvedTheme = self
    resolvedTheme.panelFill = resolved(panelFill, .panelFill)
    resolvedTheme.primaryText = resolved(primaryText, .primaryText)
    resolvedTheme.secondaryText = resolved(secondaryText, .secondaryText)
    resolvedTheme.dimText = resolved(dimText, .dimText)
    resolvedTheme.dividerColour = resolved(dividerColour, .dividerColour)
    resolvedTheme.selectionFill = resolved(selectionFill, .selectionFill)
    resolvedTheme.selectionText = resolved(selectionText, .selectionText)
    resolvedTheme.outline.colour = resolved(outline.colour, .outlineColour)
    resolvedTheme.glow.colour = resolved(glow.colour, .glowColour)
    resolvedTheme.fonts.querySize = resolved(fonts.querySize, .queryFontSize)
    resolvedTheme.fonts.titleSize = resolved(fonts.titleSize, .titleFontSize)
    resolvedTheme.fonts.detailSize = resolved(fonts.detailSize, .detailFontSize)
    return resolvedTheme
  }

  /// The size a font size token holds, or nil for a token that is no font size.
  public func fontSize(of tokenName: ThemeTokenName) -> ThemeSetting<Double>? {
    switch tokenName {
    case .queryFontSize: return fonts.querySize
    case .titleFontSize: return fonts.titleSize
    case .detailFontSize: return fonts.detailSize
    default: return nil
    }
  }
}

/// The built in themes, whose files are in `shared/theme`.
public enum BuiltInTheme: String, CaseIterable, Sendable {
  case thyme
  case system

  /// Thyme, from its own repository's release, unless configuration says
  /// otherwise (section 13).
  public static let defaultTheme = BuiltInTheme.thyme

  public var fileName: String {
    "\(rawValue).json"
  }

  /// The name the built in file carries, which no user theme may take.
  /// `ThemeLoaderTests` checks each file carries it.
  public var name: String {
    switch self {
    case .thyme: return "Thyme"
    case .system: return "System"
    }
  }
}
