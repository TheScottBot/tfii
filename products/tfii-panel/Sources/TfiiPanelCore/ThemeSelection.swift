import Foundation

public enum ThemeSelectionOutcome: Equatable, Sendable {
  /// The theme is now current; any contrast warnings are in it.
  case applied(LoadedTheme)
  /// The theme was refused and the previous one is still current.
  case refused(ThemeRefusal)
}

/// The theme in use, which only a theme that loads can replace, so a refused
/// file leaves the last good theme in use (section 13).
public struct ThemeSelection: Sendable {
  public private(set) var current: LoadedTheme

  public init(startingWith initialTheme: LoadedTheme) {
    current = initialTheme
  }

  /// Makes a built in theme current; the panel loaded it itself.
  public mutating func selectBuiltIn(_ builtInTheme: LoadedTheme) {
    current = builtInTheme
  }

  /// Offers a user theme file from the configuration folder.
  public mutating func offer(themeFileAt fileURL: URL) -> ThemeSelectionOutcome {
    apply(ThemeLoader.loadUserTheme(at: fileURL))
  }

  /// Offers a user theme's contents.
  public mutating func offer(fileContents: Data) -> ThemeSelectionOutcome {
    apply(ThemeLoader.loadUserTheme(fileContents: fileContents))
  }

  private mutating func apply(
    _ result: Result<LoadedTheme, ThemeRefusal>
  ) -> ThemeSelectionOutcome {
    switch result {
    case .success(let loadedTheme):
      current = loadedTheme
      return .applied(loadedTheme)
    case .failure(let refusal):
      return .refused(refusal)
    }
  }
}
