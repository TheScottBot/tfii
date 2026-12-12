import Foundation

/// The WCAG 2.x level AA minimum a pair must meet.
public enum ThemeContrastRequirement: Equatable, Sendable {
  /// Success criterion 1.4.3.
  case normalText
  /// Success criterion 1.4.3, for text at `ThemeContrast.largeTextMinimumSize` or more.
  case largeText
  /// Success criterion 1.4.11: the outline, the divider and the selection.
  case nonText

  public var minimumRatio: Double {
    switch self {
    case .normalText: return 4.5
    case .largeText, .nonText: return 3
    }
  }

  var label: String {
    switch self {
    case .normalText: return "normal text"
    case .largeText: return "large text"
    case .nonText: return "non text"
    }
  }
}

/// How a pair's foreground is drawn, which decides its requirement.
public enum ThemeContrastUse: Equatable, Sendable {
  /// Text, drawn at each of these font size tokens.
  case text(sizes: [ThemeTokenName])
  case nonText
}

public struct ThemeContrastPair: Equatable, Sendable {
  public let foreground: ThemeTokenName
  public let background: ThemeTokenName
  public let use: ThemeContrastUse
}

public enum ThemeContrastVerdict: Equatable, Sendable {
  case meets(ratio: Double)
  case below(ratio: Double)
  /// A side is `system`, whose value only the running panel knows.
  case skippedForSystemValue
}

public struct ThemeContrastFinding: Equatable, Sendable, CustomStringConvertible {
  public let foreground: ThemeTokenName
  public let background: ThemeTokenName
  public let requirement: ThemeContrastRequirement
  public let verdict: ThemeContrastVerdict

  public var description: String {
    let pairName = "\(foreground.rawValue) on \(background.rawValue)"
    let required = "\(String(format: "%g", requirement.minimumRatio)):1 for \(requirement.label)"
    switch verdict {
    case .meets(let ratio):
      return "\(pairName) is \(Self.ratioText(ratio)):1, meeting \(required)"
    case .below(let ratio):
      return "\(pairName) is \(Self.ratioText(ratio)):1, below \(required)"
    case .skippedForSystemValue:
      return "\(pairName) not checked: a system value is known only at run time"
    }
  }

  /// Cut, never rounded, to two places, so a ratio just under its requirement
  /// can never be shown as meeting it.
  private static func ratioText(_ ratio: Double) -> String {
    String(format: "%.2f", (ratio * 100).rounded(.down) / 100)
  }
}

public struct ThemeContrastReport: Equatable, Sendable {
  /// One finding per pair, in the order of `ThemeContrast.pairs`.
  public let findings: [ThemeContrastFinding]

  /// The pairs below their requirement: a user theme is applied with these.
  public var warnings: [ThemeContrastFinding] {
    findings.filter { finding in
      if case .below = finding.verdict { return true }
      return false
    }
  }

  public var skipped: [ThemeContrastFinding] {
    findings.filter { finding in finding.verdict == .skippedForSystemValue }
  }
}

/// WCAG 2.x relative luminance and contrast ratio, and the theme's pairs.
public enum ThemeContrast {
  /// WCAG's large text is 18 point at regular weight, which is 24 CSS
  /// pixels, and one design unit is one pixel at 100 percent. Every line is
  /// drawn at regular weight, so the bold threshold never applies.
  public static let largeTextMinimumSize = 24.0

  /// Every pair of a colour drawn on another (shared/theme/README.md).
  public static let pairs: [ThemeContrastPair] = [
    ThemeContrastPair(
      foreground: .primaryText, background: .panelFill,
      use: .text(sizes: [.queryFontSize, .titleFontSize])),
    ThemeContrastPair(
      foreground: .secondaryText, background: .panelFill, use: .text(sizes: [.detailFontSize])),
    ThemeContrastPair(
      foreground: .dimText, background: .panelFill,
      use: .text(sizes: [.queryFontSize, .detailFontSize])),
    ThemeContrastPair(
      foreground: .selectionText, background: .selectionFill,
      use: .text(sizes: [.titleFontSize, .detailFontSize])),
    ThemeContrastPair(foreground: .outlineColour, background: .panelFill, use: .nonText),
    ThemeContrastPair(foreground: .dividerColour, background: .panelFill, use: .nonText),
    ThemeContrastPair(foreground: .selectionFill, background: .panelFill, use: .nonText),
  ]

  public static func relativeLuminance(of colour: ThemeColour) -> Double {
    0.2126 * linear(colour.red) + 0.7152 * linear(colour.green) + 0.0722 * linear(colour.blue)
  }

  public static func ratio(between first: ThemeColour, and second: ThemeColour) -> Double {
    let firstLuminance = relativeLuminance(of: first)
    let secondLuminance = relativeLuminance(of: second)
    let lighter = max(firstLuminance, secondLuminance)
    let darker = min(firstLuminance, secondLuminance)
    return (lighter + 0.05) / (darker + 0.05)
  }

  /// The check once the panel knows the platform's values, for a theme with
  /// `system` tokens such as System.
  public static func check(
    _ theme: Theme, platformColours: [ThemeTokenName: ThemeColour],
    platformFontSizes: [ThemeTokenName: Double]
  ) -> ThemeContrastReport {
    check(
      theme.resolvingSystemValues(colours: platformColours, fontSizes: platformFontSizes))
  }

  public static func check(_ theme: Theme) -> ThemeContrastReport {
    ThemeContrastReport(findings: pairs.map { pair in finding(for: pair, in: theme) })
  }

  private static func finding(for pair: ThemeContrastPair, in theme: Theme) -> ThemeContrastFinding
  {
    let requirement = requirement(for: pair.use, in: theme)
    let verdict: ThemeContrastVerdict
    if case .specified(let foreground) = theme.colour(of: pair.foreground),
      case .specified(let background) = theme.colour(of: pair.background)
    {
      let pairRatio = ratio(between: foreground, and: background)
      verdict =
        pairRatio >= requirement.minimumRatio
        ? .meets(ratio: pairRatio) : .below(ratio: pairRatio)
    } else {
      verdict = .skippedForSystemValue
    }
    return ThemeContrastFinding(
      foreground: pair.foreground, background: pair.background, requirement: requirement,
      verdict: verdict)
  }

  /// Text is large only when every size it is drawn at is large. A `system`
  /// size is unknown until run time, so it counts as normal, the stricter case.
  private static func requirement(for use: ThemeContrastUse, in theme: Theme)
    -> ThemeContrastRequirement
  {
    guard case .text(let sizeTokens) = use else {
      return .nonText
    }
    let everySizeIsLarge = sizeTokens.allSatisfy { sizeToken in
      guard case .specified(let size) = theme.fontSize(of: sizeToken) else {
        return false
      }
      return size >= largeTextMinimumSize
    }
    return everySizeIsLarge ? .largeText : .normalText
  }

  /// The sRGB transfer function's inverse, with WCAG 2.x's 0.04045 threshold.
  private static func linear(_ channel: UInt8) -> Double {
    let fraction = Double(channel) / 255
    return fraction <= 0.04045 ? fraction / 12.92 : pow((fraction + 0.055) / 1.055, 2.4)
  }
}
