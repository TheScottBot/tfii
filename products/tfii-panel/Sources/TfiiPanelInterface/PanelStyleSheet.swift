// A theme as AppKit draws it: each `system` token resolved to the platform's
// value, as shared/theme/system.json's notes name them, the fonts made, and
// the accessibility preferences applied (section 13). No colour or size is
// written here except the platform's own: the theme supplies the rest.

import AppKit
import CoreText
import TfiiPanelCore
import TfiiPanelModel

/// The platform's values for `system` tokens.
public enum PlatformTheme {
  /// The platform colour each `system` colour token names
  /// (shared/theme/system.json, notes). Dynamic, so they follow the
  /// appearance as it changes.
  @MainActor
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
  /// appearance: a translucent platform colour is composited over the colour
  /// it is drawn on, as it is seen.
  @MainActor
  public static func contrast(of theme: Theme, in appearance: NSAppearance) -> ThemeContrastReport {
    var colours: [ThemeTokenName: ThemeColour] = [:]
    appearance.performAsCurrentDrawingAppearance {
      let panelFill = opaque(colour(for: .panelFill), over: nil)
      let selectionFill = opaque(colour(for: .selectionFill), over: panelFill)
      for tokenName in colourTokens {
        let background = tokenName == .selectionText ? selectionFill : panelFill
        colours[tokenName] = themeColour(opaque(colour(for: tokenName), over: background))
      }
    }
    var sizes: [ThemeTokenName: Double] = [:]
    for tokenName in fontSizeTokens {
      sizes[tokenName] = fontSize(for: tokenName)
    }
    return ThemeContrast.check(theme, platformColours: colours, platformFontSizes: sizes)
  }

  /// One `system` colour as drawn in the appearance, composited over the
  /// panel fill where it is translucent, as `contrast(of:in:)` reads it.
  @MainActor
  static func resolvedColour(_ tokenName: ThemeTokenName, in appearance: NSAppearance)
    -> ThemeColour
  {
    var components = (0.0, 0.0, 0.0)
    appearance.performAsCurrentDrawingAppearance {
      let panelFill = opaque(colour(for: .panelFill), over: nil)
      components = opaque(colour(for: tokenName), over: panelFill)
    }
    return themeColour(components)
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
  public let cornerRadius: Double
  public let queryFont: NSFont
  public let titleFont: NSFont
  public let detailFont: NSFont
  public let layout: ThemeLayout
  /// Set when the theme's font is not installed and the system font is used.
  public let fontProblem: String?

  public init(theme: Theme, preferences: ThemeAccessibilityPreferences) {
    let effective = theme.effective(under: preferences)
    func resolved(_ setting: ThemeSetting<ThemeColour>, _ tokenName: ThemeTokenName) -> NSColor {
      switch setting {
      case .specified(let colour):
        NSColor(
          srgbRed: CGFloat(colour.red) / 255, green: CGFloat(colour.green) / 255,
          blue: CGFloat(colour.blue) / 255, alpha: 1)
      case .system:
        PlatformTheme.colour(for: tokenName)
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
