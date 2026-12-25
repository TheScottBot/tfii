// A theme as AppKit draws it: each `system` token resolved to the platform's
// value, as shared/theme/system.json's notes name them, a `system` colour
// strengthened where it falls short of AA (DP3), the fonts made, and the
// accessibility preferences applied (section 13). No colour or size is
// written here except the platform's own: the theme supplies the rest.

import AppKit
import CoreText
import Synchronization
import TfiiPanelCore
import TfiiPanelModel

/// The platform's values for `system` tokens.
public enum PlatformTheme {
  /// The platform colour each `system` colour token names
  /// (shared/theme/system.json, notes). Dynamic, so they follow the
  /// appearance as it changes.
  static func colour(for tokenName: ThemeTokenName) -> NSColor {
    switch tokenName {
    case .panelFill: .windowBackgroundColor
    case .primaryText: .labelColor
    case .secondaryText: .secondaryLabelColor
    case .dimText: .tertiaryLabelColor
    case .dividerColour, .outlineColour: .separatorColor
    case .selectionFill: .controlAccentColor
    case .selectionText: .alternateSelectedControlTextColor
    default: .clear
    }
  }

  /// The platform's sizes for `system` font size tokens: a search field and
  /// body text at the system font size, details at the small size.
  static func fontSize(for tokenName: ThemeTokenName) -> Double {
    switch tokenName {
    case .detailFontSize: Double(NSFont.smallSystemFontSize)
    default: Double(NSFont.systemFontSize)
    }
  }

  /// The platform gives no reading of a panel's corner radius or edge width,
  /// so a `system` corner is this many points (WE9 author gate) and a
  /// `system` edge one point.
  static let systemCornerRadius = 12.0
  static let systemOutlineWidth = 1.0

  static let colourTokens: [ThemeTokenName] = [
    .panelFill, .primaryText, .secondaryText, .dimText, .dividerColour, .selectionFill,
    .selectionText, .outlineColour,
  ]
  static let fontSizeTokens: [ThemeTokenName] = [.queryFontSize, .titleFontSize, .detailFontSize]

  /// The theme's contrast with its `system` values resolved in the given
  /// appearance, as the panel draws them: a translucent platform colour is
  /// composited over the colour it is drawn on, and strengthened where it
  /// falls short (DP3).
  public static func contrast(of theme: Theme, in appearance: NSAppearance) -> ThemeContrastReport {
    ThemeContrast.check(
      theme, platformColours: resolvedColours(of: theme, in: appearance),
      platformFontSizes: fontSizes)
  }

  /// Each of the theme's `system` colours as the panel draws it in the
  /// appearance: the platform's colour, opaque, composited over what it is
  /// drawn on, then strengthened by the least change that meets its pair's
  /// AA requirement (`ThemeContrastStrengthening`). `accent` stands in for
  /// the system accent colour when given, so a test can choose one.
  public static func resolvedColours(
    of theme: Theme, in appearance: NSAppearance,
    remembering strengthenings: StrengtheningMemory? = nil, accent: NSColor? = nil
  ) -> [ThemeTokenName: ThemeColour] {
    func platformColour(_ tokenName: ThemeTokenName) -> NSColor {
      if tokenName == .selectionFill, let accent { return accent }
      return colour(for: tokenName)
    }
    var platformColours: [ThemeTokenName: ThemeColour] = [:]
    appearance.performAsCurrentDrawingAppearance {
      let panelFill = drawnBackground(theme.panelFill, .panelFill, over: nil)
      let selectionFill: (Double, Double, Double)
      if case .specified = theme.selectionFill {
        selectionFill = drawnBackground(theme.selectionFill, .selectionFill, over: panelFill)
      } else {
        selectionFill = opaque(platformColour(.selectionFill), over: panelFill)
      }
      for tokenName in colourTokens {
        let background = tokenName == .selectionText ? selectionFill : panelFill
        platformColours[tokenName] = themeColour(
          opaque(platformColour(tokenName), over: tokenName == .panelFill ? nil : background))
      }
    }
    if let remembered = strengthenings?.colours(for: platformColours) { return remembered }
    let strengthened = ThemeContrastStrengthening.strengthenedPlatformColours(
      of: theme, platformColours: platformColours, platformFontSizes: fontSizes)
    strengthenings?.remember(strengthened, for: platformColours)
    return strengthened
  }

  /// One `system` colour of the theme as the panel draws it in the
  /// appearance, as `resolvedColours(of:in:)` gives it.
  static func resolvedColour(
    _ tokenName: ThemeTokenName, of theme: Theme, in appearance: NSAppearance
  ) -> ThemeColour {
    if let colour = resolvedColours(of: theme, in: appearance)[tokenName] { return colour }
    var components = (0.0, 0.0, 0.0)
    appearance.performAsCurrentDrawingAppearance {
      components = opaque(colour(for: tokenName), over: nil)
    }
    return themeColour(components)
  }

  /// The strengthened colours already worked out for a theme, by the
  /// platform colours they came from, so a colour resolved at every redraw
  /// does not search afresh. The platform colours change only with the
  /// appearance, Increase Contrast and the accent, so it stays small.
  public final class StrengtheningMemory: Sendable {
    static let maximumRemembered = 16
    private let remembered = Mutex<[[ThemeTokenName: ThemeColour]: [ThemeTokenName: ThemeColour]]>(
      [:])

    public init() {}

    public func colours(for platformColours: [ThemeTokenName: ThemeColour])
      -> [ThemeTokenName: ThemeColour]?
    {
      remembered.withLock { remembered in remembered[platformColours] }
    }

    public func remember(
      _ strengthened: [ThemeTokenName: ThemeColour],
      for platformColours: [ThemeTokenName: ThemeColour]
    ) {
      remembered.withLock { remembered in
        if remembered.count >= Self.maximumRemembered { remembered.removeAll() }
        remembered[platformColours] = strengthened
      }
    }
  }

  /// A `system` colour token as a colour that resolves itself afresh in
  /// whatever appearance it is drawn in, so it still follows light and dark,
  /// Increase Contrast and the accent colour, strengthened as
  /// `resolvedColours(of:in:)` gives it.
  static func drawnColour(
    for tokenName: ThemeTokenName, of theme: Theme, remembering strengthenings: StrengtheningMemory
  ) -> NSColor {
    NSColor(name: nil) { appearance in
      let resolved = resolvedColours(of: theme, in: appearance, remembering: strengthenings)
      guard let colour = resolved[tokenName] else { return colour(for: tokenName) }
      return NSColor(
        srgbRed: CGFloat(colour.red) / 255, green: CGFloat(colour.green) / 255,
        blue: CGFloat(colour.blue) / 255, alpha: 1)
    }
  }

  private static var fontSizes: [ThemeTokenName: Double] {
    var sizes: [ThemeTokenName: Double] = [:]
    for tokenName in fontSizeTokens {
      sizes[tokenName] = fontSize(for: tokenName)
    }
    return sizes
  }

  /// A background as drawn: the theme's own colour, or the platform's
  /// composited over what is beneath it.
  private static func drawnBackground(
    _ setting: ThemeSetting<ThemeColour>, _ tokenName: ThemeTokenName,
    over background: (Double, Double, Double)?
  ) -> (Double, Double, Double) {
    if case .specified(let colour) = setting {
      return (Double(colour.red) / 255, Double(colour.green) / 255, Double(colour.blue) / 255)
    }
    return opaque(colour(for: tokenName), over: background)
  }

  /// sRGB components with any transparency composited over the background.
  private static func opaque(_ colour: NSColor, over background: (Double, Double, Double)?) -> (
    Double, Double, Double
  ) {
    guard let srgb = colour.usingColorSpace(.sRGB) else { return (0, 0, 0) }
    let alpha = Double(srgb.alphaComponent)
    let base = background ?? (1, 1, 1)
    return (
      Double(srgb.redComponent) * alpha + base.0 * (1 - alpha),
      Double(srgb.greenComponent) * alpha + base.1 * (1 - alpha),
      Double(srgb.blueComponent) * alpha + base.2 * (1 - alpha)
    )
  }

  private static func themeColour(_ components: (Double, Double, Double)) -> ThemeColour {
    func channel(_ value: Double) -> UInt8 { UInt8((min(max(value, 0), 1) * 255).rounded()) }
    return ThemeColour(
      red: channel(components.0), green: channel(components.1), blue: channel(components.2))
  }
}

/// Everything the native panel draws with, from one theme.
@MainActor
public struct PanelStyleSheet {
  public let panelFill: NSColor
  public let primaryText: NSColor
  public let secondaryText: NSColor
  public let dimText: NSColor
  public let divider: NSColor
  public let selectionFill: NSColor
  public let selectionText: NSColor
  public let outline: NSColor
  public let glow: NSColor
  public let outlineWidth: Double
  /// The glow's peak opacity: 0 when increased contrast or reduced
  /// transparency is asked for (section 13).
  public let glowOpacity: Double
  public let glowRadius: Double
  /// How many box blurs spread the glow, as the drawn panel draws it.
  public let glowPasses: Int
  public let cornerRadius: Double
  public let queryFont: NSFont
  public let titleFont: NSFont
  public let detailFont: NSFont
  public let layout: ThemeLayout
  /// Set when the theme's font is not installed and the system font is used.
  public let fontProblem: String?

  /// How far a row's neighbour line stands below its detail line, and so
  /// what it adds to the theme's `row_pitch`: one line of the detail font,
  /// ascender to descender, rounded up to a whole unit, as the drawn panel's
  /// renderer has it.
  public var detailLineStep: Double {
    Self.lineHeight(of: detailFont)
  }

  /// Every row's height, with neighbours or without (shared/theme/README.md).
  public var rowHeight: Double {
    layout.rowPitch + detailLineStep
  }

  /// How far past a whole unit a line may be and still not be rounded up:
  /// AppKit's metrics can be a hair above the font file's, which the drawn
  /// panel's renderer reads with the same tolerance.
  private static let lineRoundingTolerance = 0.01

  /// A font's line, ascender to descender, rounded up to a whole unit.
  static func lineHeight(of font: NSFont) -> Double {
    ceil(font.ascender - font.descender - lineRoundingTolerance)
  }

  public init(theme: Theme, preferences: ThemeAccessibilityPreferences) {
    let effective = theme.effective(under: preferences)
    let strengthenings = PlatformTheme.StrengtheningMemory()
    func resolved(_ setting: ThemeSetting<ThemeColour>, _ tokenName: ThemeTokenName) -> NSColor {
      switch setting {
      case .specified(let colour):
        NSColor(
          srgbRed: CGFloat(colour.red) / 255, green: CGFloat(colour.green) / 255,
          blue: CGFloat(colour.blue) / 255, alpha: 1)
      case .system:
        PlatformTheme.drawnColour(
          for: tokenName, of: effective, remembering: strengthenings)
      }
    }
    func resolved(_ setting: ThemeSetting<Double>, system: Double) -> Double {
      if case .specified(let value) = setting { return value }
      return system
    }
    panelFill = resolved(effective.panelFill, .panelFill)
    primaryText = resolved(effective.primaryText, .primaryText)
    secondaryText = resolved(effective.secondaryText, .secondaryText)
    dimText = resolved(effective.dimText, .dimText)
    divider = resolved(effective.dividerColour, .dividerColour)
    selectionFill = resolved(effective.selectionFill, .selectionFill)
    selectionText = resolved(effective.selectionText, .selectionText)
    outline = resolved(effective.outline.colour, .outlineColour)
    glow = resolved(effective.glow.colour, .glowColour)
    outlineWidth = resolved(effective.outline.width, system: PlatformTheme.systemOutlineWidth)
    glowOpacity = effective.glow.isDrawn ? effective.glow.strength : 0
    glowRadius = effective.glow.radius
    glowPasses = effective.glow.passes
    cornerRadius = resolved(effective.cornerRadius, system: PlatformTheme.systemCornerRadius)
    layout = effective.layout
    let fonts = Self.fonts(for: effective.fonts)
    queryFont = fonts.query
    titleFont = fonts.title
    detailFont = fonts.detail
    fontProblem = fonts.problem
  }

  private static func fonts(for themeFonts: ThemeFonts) -> (
    query: NSFont, title: NSFont, detail: NSFont, problem: String?
  ) {
    func size(_ setting: ThemeSetting<Double>, _ tokenName: ThemeTokenName) -> CGFloat {
      if case .specified(let value) = setting { return CGFloat(value) }
      return CGFloat(PlatformTheme.fontSize(for: tokenName))
    }
    let querySize = size(themeFonts.querySize, .queryFontSize)
    let titleSize = size(themeFonts.titleSize, .titleFontSize)
    let detailSize = size(themeFonts.detailSize, .detailFontSize)
    guard case .specified(let family) = themeFonts.family else {
      return (
        .systemFont(ofSize: querySize), .systemFont(ofSize: titleSize),
        .systemFont(ofSize: detailSize), nil
      )
    }
    PanelFonts.registerBundledFonts()
    let manager = NSFontManager.shared
    guard let query = manager.font(withFamily: family, traits: [], weight: 5, size: querySize),
      let title = manager.font(withFamily: family, traits: [], weight: 5, size: titleSize),
      let detail = manager.font(withFamily: family, traits: [], weight: 5, size: detailSize)
    else {
      return (
        .systemFont(ofSize: querySize), .systemFont(ofSize: titleSize),
        .systemFont(ofSize: detailSize),
        "The theme's font \(family) is not available, so the system font is used"
      )
    }
    return (query, title, detail, nil)
  }
}

/// The fonts the panel carries, registered for this process only, so
/// nothing is installed on the system.
@MainActor
enum PanelFonts {
  private static var registered = false

  static func registerBundledFonts() {
    guard !registered, let fontFile = PanelResources.fontFile else { return }
    registered = true
    var registrationError: Unmanaged<CFError>?
    if !CTFontManagerRegisterFontsForURL(fontFile as CFURL, .process, &registrationError) {
      // An unregistered font shows as the fallback with its problem stated
      // by the style sheet; the error itself is released here.
      registrationError?.release()
    }
  }
}
