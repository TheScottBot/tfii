import CryptoKit
import Foundation
import TfiiPanelCore
import TfiiPanelModel
import XCTest

final class PanelResourcesTests: XCTestCase {
  private static var repositoryRoot: URL {
    var directory = URL(fileURLWithPath: #filePath)
    for _ in 0..<5 {
      directory.deleteLastPathComponent()
    }
    return directory
  }

  func testEveryBuiltInThemeLoadsFromTheBundle() throws {
    for builtInTheme in BuiltInTheme.allCases {
      let loaded = try PanelResources.loadBuiltInTheme(builtInTheme).get()
      XCTAssertEqual(loaded.theme.name, builtInTheme.name)
    }
  }

  func testTheBundledThemesAreTheSharedFilesByteForByte() throws {
    for builtInTheme in BuiltInTheme.allCases {
      let shared = try Data(
        contentsOf: Self.repositoryRoot.appendingPathComponent("shared/theme")
          .appendingPathComponent(builtInTheme.fileName))
      XCTAssertEqual(try PanelResources.builtInThemeContents(builtInTheme), shared)
    }
  }

  /// The vendored font is kept verbatim (datum 0.13): the file in
  /// third_party and the copy in the bundle both match SHA256SUMS.
  func testTheVendoredFontAndItsLicenceMatchTheirRecordedDigests() throws {
    let vendoredDirectory = Self.repositoryRoot.appendingPathComponent("third_party/jetbrainsmono")
    let sums = try String(
      contentsOf: vendoredDirectory.appendingPathComponent("SHA256SUMS"), encoding: .utf8)
    var checked: [String] = []
    for line in sums.split(separator: "\n") {
      let parts = line.split(separator: " ", omittingEmptySubsequences: true)
      XCTAssertEqual(parts.count, 2, "malformed SHA256SUMS line")
      let recordedDigest = String(parts[0])
      let fileName = String(parts[1])
      let vendored = try Data(contentsOf: vendoredDirectory.appendingPathComponent(fileName))
      XCTAssertEqual(Self.sha256(vendored), recordedDigest, fileName)
      let bundled = try Data(
        contentsOf: try XCTUnwrap(PanelResources.fontFolderFile(named: fileName)))
      XCTAssertEqual(Self.sha256(bundled), recordedDigest, "bundled \(fileName)")
      checked.append(fileName)
    }
    XCTAssertEqual(checked, ["JetBrainsMono-Regular.ttf", "OFL.txt"])
    XCTAssertEqual(PanelResources.fontFile?.lastPathComponent, "JetBrainsMono-Regular.ttf")
  }

  func testUserThemesAreReadFromTheThemesFolderAndRefusalsNamedByFile() throws {
    let folder = FileManager.default.temporaryDirectory.appendingPathComponent(
      "tfii-panel-user-themes-\(UUID().uuidString)")
    try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
    defer { try? FileManager.default.removeItem(at: folder) }
    let thyme = try PanelResources.builtInThemeContents(.thyme)
    let midnight = String(decoding: thyme, as: UTF8.self).replacingOccurrences(
      of: "\"name\": \"Thyme\"", with: "\"name\": \"Midnight\"")
    try Data(midnight.utf8).write(to: folder.appendingPathComponent("midnight.json"))
    try thyme.write(to: folder.appendingPathComponent("copy-of-thyme.json"))
    try Data("not a theme".utf8).write(to: folder.appendingPathComponent("notes.txt"))

    let found = UserThemeFolder.read(folder)
    XCTAssertEqual(found.themes.map(\.theme.name), ["Midnight"])
    XCTAssertEqual(found.refusals.count, 1)
    XCTAssertEqual(found.refusals.first?.fileName, "copy-of-thyme.json")
    XCTAssertEqual(found.refusals.first?.refusal.reason, .builtInName)
  }

  func testAMissingThemesFolderIsNoThemesAndNoProblem() {
    let found = UserThemeFolder.read(URL(fileURLWithPath: "/nonexistent/tfii/themes"))
    XCTAssertEqual(found.themes.count, 0)
    XCTAssertEqual(found.refusals.count, 0)
  }

  func testTheThemesFolderIsInTheConfigurationFolder() {
    XCTAssertEqual(
      UserThemeFolder.location(homeDirectory: "/Users/someone").path,
      "/Users/someone/Library/Application Support/tfii/themes")
  }

  private static func sha256(_ contents: Data) -> String {
    SHA256.hash(data: contents).map { byte in String(format: "%02x", byte) }.joined()
  }
}
