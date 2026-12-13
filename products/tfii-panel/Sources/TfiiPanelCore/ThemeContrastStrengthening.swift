import Foundation

/// The System theme's platform colours made strong enough for WCAG AA
/// (section 13; IMPLEMENTATION_DEVIATIONS.md DP3, the author's decision of
/// 13 December 2026: stronger colours). Each `system` colour starts as the
/// platform resolves it, so it still follows light and dark, Increase
/// Contrast and the user's accent colour, and is changed only where it falls
/// short of its pair's requirement, by the least change that meets it. A
/// theme's own colours are never changed: a user theme that falls short is
/// applied with a warning, because the user chose it.
public enum ThemeContrastStrengthening {
  /// A strengthened colour is taken this far past its requirement, so a
  /// ratio the panel draws is never just under it by rounding.
  public static let marginAboveRequirement = 0.05

  /// How finely a colour is moved towards black or white: one step is one
  /// part in 255 of the way, the finest change an 8 bit channel can show.
  static let mixingSteps = 255

  /// The colour moved straight towards black or towards white, whichever
  /// needs less change, by the least that meets `minimumRatio` against the
  /// background; the colour itself when it already meets it.
  public static func strengthened(
    _ colour: ThemeColour, against background: ThemeColour, toAtLeast minimumRatio: Double
  ) -> ThemeColour {
    if ThemeContrast.ratio(between: colour, and: background) >= minimumRatio {
      return colour
    }
    let goal = minimumRatio + marginAboveRequirement
    func meetsGoal(_ candidate: ThemeColour) -> Bool {
      ThemeContrast.ratio(between: candidate, and: background) >= goal
    }
    let towardsBlack = leastMix(of: colour, towards: .black, satisfying: meetsGoal)
    let towardsWhite = leastMix(of: colour, towards: .white, satisfying: meetsGoal)
    switch (towardsBlack, towardsWhite) {
    case (let black?, let white?):
      return black.steps <= white.steps ? black.colour : white.colour
    case (let black?, nil):
      return black.colour
    case (nil, let white?):
      return white.colour
    case (nil, nil):
      // No background is that close to both ends; the end further from it
      // gives the most contrast there is.
      let blackEnd = mixed(colour, towards: .black, steps: mixingSteps)
      let whiteEnd = mixed(colour, towards: .white, steps: mixingSteps)
      return ThemeContrast.ratio(between: blackEnd, and: background)
        >= ThemeContrast.ratio(between: whiteEnd, and: background) ? blackEnd : whiteEnd
    }
  }

  /// The colours to draw in place of the platform's `system` values: each of
  /// the theme's `system` colour tokens, keyed by token, strengthened where
  /// a pair it is in falls short. `platformColours` holds the platform's
  /// values, opaque, each translucent one composited over what it is drawn
  /// on; tokens the theme specifies are absent from the result.
  public static func strengthenedPlatformColours(
    of theme: Theme, platformColours: [ThemeTokenName: ThemeColour],
    platformFontSizes: [ThemeTokenName: Double]
  ) -> [ThemeTokenName: ThemeColour] {
    let resolvedTheme = theme.resolvingSystemValues(
      colours: platformColours, fontSizes: platformFontSizes)
    var colours: [ThemeTokenName: ThemeColour] = [:]
    var systemTokens: Set<ThemeTokenName> = []
    for pair in ThemeContrast.pairs {
      for tokenName in [pair.foreground, pair.background] {
        if theme.colour(of: tokenName) == .system { systemTokens.insert(tokenName) }
        if case .specified(let colour) = resolvedTheme.colour(of: tokenName) {
          colours[tokenName] = colour
        }
      }
    }
    var requirements: [ThemeTokenName: Double] = [:]
    for finding in ThemeContrast.check(resolvedTheme).findings {
      requirements[finding.foreground] = finding.requirement.minimumRatio
    }
    if let panelFill = colours[.panelFill] {
      for tokenName in [
        ThemeTokenName.primaryText, .secondaryText, .dimText, .outlineColour, .dividerColour,
      ]
      where systemTokens.contains(tokenName) {
        guard let colour = colours[tokenName], let minimumRatio = requirements[tokenName] else {
          continue
        }
        colours[tokenName] = strengthened(colour, against: panelFill, toAtLeast: minimumRatio)
      }
      strengthenSelection(
        in: &colours, on: panelFill, systemTokens: systemTokens,
        fillRatio: requirements[.selectionFill], textRatio: requirements[.selectionText])
    }
    return colours.filter { tokenName, _ in
      systemTokens.contains(tokenName) && platformColours[tokenName] != nil
    }
  }

  /// The selected row: the accent fill kept when both its pairs meet,
  /// otherwise moved away from the text's lightness by the least that makes
  /// both meet, the text kept as the platform draws it. When no shade of the
  /// accent does, the selection inverts as Thyme's does: the primary text
  /// colour as the fill and the panel colour as the text.
  private static func strengthenSelection(
    in colours: inout [ThemeTokenName: ThemeColour], on panelFill: ThemeColour,
    systemTokens: Set<ThemeTokenName>, fillRatio: Double?, textRatio: Double?
  ) {
    guard let fill = colours[.selectionFill], let text = colours[.selectionText],
      let fillRatio, let textRatio
    else { return }
    let fillIsSystem = systemTokens.contains(.selectionFill)
    let textIsSystem = systemTokens.contains(.selectionText)
    func meets(_ candidateFill: ThemeColour, _ candidateText: ThemeColour, margin: Double)
      -> Bool
    {
      ThemeContrast.ratio(between: candidateFill, and: panelFill) >= fillRatio + margin
        && ThemeContrast.ratio(between: candidateText, and: candidateFill) >= textRatio + margin
    }
    if meets(fill, text, margin: 0) { return }
    guard fillIsSystem else {
      if textIsSystem {
        colours[.selectionText] = strengthened(text, against: fill, toAtLeast: textRatio)
      }
      return
    }
    let awayFromText: MixingEnd =
      ThemeContrast.relativeLuminance(of: text) > ThemeContrast.relativeLuminance(of: fill)
      ? .black : .white
    if let moved = leastMix(
      of: fill, towards: awayFromText,
      satisfying: { candidate in meets(candidate, text, margin: marginAboveRequirement) })
    {
      colours[.selectionFill] = moved.colour
      return
    }
    guard textIsSystem, let primaryText = colours[.primaryText] else { return }
    colours[.selectionFill] = primaryText
    colours[.selectionText] = panelFill
  }

  enum MixingEnd {
    case black
    case white
  }

  /// The fewest steps towards the end at which the mixed colour satisfies
  /// the test, and that colour; nil when even the end itself does not.
  private static func leastMix(
    of colour: ThemeColour, towards end: MixingEnd, satisfying isSatisfied: (ThemeColour) -> Bool
  ) -> (steps: Int, colour: ThemeColour)? {
    for steps in 0...mixingSteps {
      let candidate = mixed(colour, towards: end, steps: steps)
      if isSatisfied(candidate) { return (steps, candidate) }
    }
    return nil
  }

  /// The colour moved `steps` parts in 255 of the way to black or white,
  /// each sRGB channel alike, so a grey stays grey and a hue keeps its hue.
  static func mixed(_ colour: ThemeColour, towards end: MixingEnd, steps: Int) -> ThemeColour {
    let target = end == .black ? 0.0 : 255.0
    let fraction = Double(steps) / Double(mixingSteps)
    func channel(_ value: UInt8) -> UInt8 {
      UInt8((Double(value) + (target - Double(value)) * fraction).rounded())
    }
    return ThemeColour(
      red: channel(colour.red), green: channel(colour.green), blue: channel(colour.blue))
  }
}
