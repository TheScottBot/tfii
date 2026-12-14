import Foundation
import TfiiPanelModel
import XCTest

/// The information property list WE10 places in the app bundle: it declares
/// exactly the summon link's scheme, the panel's identifier (WD12), an agent
/// app with no Dock icon, and the app icon the release assembles into
/// Contents/Resources.
final class InfoPropertyListTests: UnseenWindowsTestCase {
  private func propertyList() throws -> [String: Any] {
    var directory = URL(fileURLWithPath: #filePath)
    directory.deleteLastPathComponent()
    directory.deleteLastPathComponent()
    directory.deleteLastPathComponent()
    let contents = try Data(contentsOf: directory.appendingPathComponent("AppBundle/Info.plist"))
    return try XCTUnwrap(
      try PropertyListSerialization.propertyList(from: contents, format: nil) as? [String: Any])
  }

  func testTheOnlyDeclaredSchemeIsTheSummonLinks() throws {
    let urlTypes = try XCTUnwrap(try propertyList()["CFBundleURLTypes"] as? [[String: Any]])
    let schemes = urlTypes.flatMap { urlType in urlType["CFBundleURLSchemes"] as? [String] ?? [] }
    XCTAssertEqual(schemes, [SummonLink.scheme])
  }

  func testTheIdentifierIsThePanelsOwnAndItIsAnAgentApp() throws {
    let plist = try propertyList()
    XCTAssertEqual(plist["CFBundleIdentifier"] as? String, "io.github.thescottbot.tfii-panel")
    XCTAssertEqual(plist["LSUIElement"] as? Bool, true)
    XCTAssertEqual(plist["CFBundleExecutable"] as? String, "TfiiPanel")
    XCTAssertEqual(plist["LSMinimumSystemVersion"] as? String, "27.2")
  }

  /// The release puts AppIcon.icns, drawn from the tray icon, in
  /// Contents/Resources (packaging/macos/make-app-icon.sh).
  func testTheIconFileIsTheAssembledAppIcon() throws {
    XCTAssertEqual(try propertyList()["CFBundleIconFile"] as? String, "AppIcon")
  }
}
