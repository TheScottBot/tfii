/// The system's display preferences that change how any theme is drawn.
public struct ThemeAccessibilityPreferences: Equatable, Sendable {
  public static let none = ThemeAccessibilityPreferences(
    increasedContrast: false, reducedTransparency: false)

  public var increasedContrast: Bool
  public var reducedTransparency: Bool

  public init(increasedContrast: Bool, reducedTransparency: Bool) {
    self.increasedContrast = increasedContrast
    self.reducedTransparency = reducedTransparency
  }
}

extension Theme {
  /// The theme as drawn under the given preferences. A glow is a soft,
  /// translucent edge, which both preferences ask the panel to give up, so
  /// its strength, its peak alpha, goes to 0 and nothing of it is drawn; the
  /// outline alone marks the edge: solid, since colours are opaque, and at
  /// least one unit wide (section 13).
  public func effective(under preferences: ThemeAccessibilityPreferences) -> Theme {
    guard preferences.increasedContrast || preferences.reducedTransparency else {
      return self
    }
    var effective = self
    effective.glow.strength = 0
    // A system width is the platform's, which widens its own edges already.
    if case .specified(let width) = outline.width {
      effective.outline.width = .specified(max(width, ThemeOutline.minimumSolidWidth))
    }
    return effective
  }
}
