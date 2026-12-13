// The files the panel carries in its resource bundle: the built in themes,
// copied from shared/theme, and JetBrains Mono, vendored in
// third_party/jetbrainsmono (datum 0.13). Both reach the bundle through
// links in this target's folder, because SwiftPM copies resources only from
// inside a target and Module B allows no second copy of a file
// (IMPLEMENTATION_DEVIATIONS.md, DP1).

import Foundation
import TfiiPanelCore

public enum PanelResources {
  static let themesFolderName = "Themes"
  static let fontsFolderName = "Fonts"
  public static let fontFileName = "JetBrainsMono-Regular.ttf"

  /// Why a bundled file could not be read: always a fault in the build, shown
  /// rather than skipped.
  public struct MissingResource: Error, Equatable, CustomStringConvertible {
    public let path: String
    public var description: String { "the panel's bundle has no \(path)" }
  }

  public static func builtInThemeContents(_ builtInTheme: BuiltInTheme) throws -> Data {
    let path = "\(themesFolderName)/\(builtInTheme.fileName)"
    guard let fileURL = Bundle.module.resourceURL?.appendingPathComponent(path) else {
      throw MissingResource(path: path)
    }
    do {
      return try Data(contentsOf: fileURL)
    } catch {
      throw MissingResource(path: path)
    }
  }

  /// A built in theme, read from the bundle by the format's rules alone.
  public static func loadBuiltInTheme(_ builtInTheme: BuiltInTheme) -> Result<
    LoadedTheme, ThemeRefusal
  > {
    guard let contents = try? builtInThemeContents(builtInTheme) else {
      return .failure(ThemeRefusal(reason: .unreadableFile))
    }
    return ThemeLoader.load(fileContents: contents)
  }

  /// A file of the vendored font's folder: the font, its licence or its
  /// digests.
  public static func fontFolderFile(named fileName: String) -> URL? {
    guard
      let fileURL = Bundle.module.resourceURL?.appendingPathComponent(fontsFolderName)
        .appendingPathComponent(fileName),
      FileManager.default.fileExists(atPath: fileURL.path)
    else {
      return nil
    }
    return fileURL
  }

  /// JetBrains Mono Regular, which the Thyme theme names.
  public static var fontFile: URL? {
    fontFolderFile(named: fontFileName)
  }
}

/// A user theme file that was refused, named by its file.
public struct UserThemeRefusal: Sendable {
  public let fileName: String
  public let refusal: ThemeRefusal

  public var explanation: String {
    "The theme file \(fileName) is refused: \(refusal)"
  }
}

public struct UserThemes: Sendable {
  public let themes: [LoadedTheme]
  public let refusals: [UserThemeRefusal]
  /// Set when the folder held more theme files than are read.
  public let filesNotRead: Int
}

/// The folder of the user's own themes (section 13): `themes` in the
/// configuration folder section 15 names, beside the daemon's socket folder.
public enum UserThemeFolder {
  /// The most theme files read. A menu of more would not be usable, and a
  /// folder filled by mistake is not read without end (datum 0.10).
  public static let maximumFiles = 64
  static let configurationFolderUnderHome = "Library/Application Support/tfii"
  static let folderName = "themes"
  static let fileExtension = "json"

  public static func location(homeDirectory: String) -> URL {
    URL(fileURLWithPath: homeDirectory, isDirectory: true)
      .appendingPathComponent(configurationFolderUnderHome, isDirectory: true)
      .appendingPathComponent(folderName, isDirectory: true)
  }

  /// Every theme file in the folder, in name order. A missing folder is no
  /// themes: the folder is the user's to make.
  public static func read(_ folder: URL) -> UserThemes {
    let names: [String]
    do {
      names = try FileManager.default.contentsOfDirectory(atPath: folder.path)
    } catch {
      return UserThemes(themes: [], refusals: [], filesNotRead: 0)
    }
    let themeFileNames = names.filter { name in
      (name as NSString).pathExtension == fileExtension && !name.hasPrefix(".")
    }.sorted()
    var themes: [LoadedTheme] = []
    var refusals: [UserThemeRefusal] = []
    for fileName in themeFileNames.prefix(maximumFiles) {
      switch ThemeLoader.loadUserTheme(at: folder.appendingPathComponent(fileName)) {
      case .success(let loadedTheme):
        themes.append(loadedTheme)
      case .failure(let refusal):
        refusals.append(UserThemeRefusal(fileName: fileName, refusal: refusal))
      }
    }
    return UserThemes(
      themes: themes, refusals: refusals,
      filesNotRead: max(0, themeFileNames.count - maximumFiles))
  }
}
