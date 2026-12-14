// Independent tests (test-T9) of the AppKit side: the tray icon's C ABI
// misused on purpose, the template image kept to the System theme, a chord
// whose registration fails, the status item's muted state and accessible
// label, and the bundled font actually used by the Thyme theme.

import AppKit
import CTfiiDrawnPanelFFI
import Carbon.HIToolbox
import CoreText
import TfiiPanelCore
import TfiiPanelInterface
import TfiiPanelModel
import TfiiProtocol
import XCTest

@MainActor
final class IndependentInterfaceTests: UnseenWindowsTestCase {
  private static let untouched: UInt8 = 0xAB

  // MARK: The C ABI, misused

  func testEveryMisuseOfTheCABIIsRefusedWithItsStatusAndWritesNothing() {
    let size: UInt32 = 16
    let length = tfii_tray_icon_buffer_length(size)
    XCTAssertEqual(length, 16 * 16 * 4)
    XCTAssertEqual(tfii_tray_icon_buffer_length(7), 0)
    XCTAssertEqual(tfii_tray_icon_buffer_length(257), 0)
    XCTAssertEqual(tfii_tray_icon_buffer_length(UInt32.max), 0)

    var buffer = [UInt8](repeating: Self.untouched, count: length)
    let cases: [(String, Int32, (UnsafeMutablePointer<UInt8>) -> Int32)] = [
      (
        "size below", TFII_TRAY_ICON_STATUS_SIZE_OUT_OF_RANGE,
        { destination in
          tfii_tray_icon_render(7, 0, 0, 0, TFII_TRAY_ICON_STATE_ACTIVE, destination, length)
        }
      ),
      (
        "size above", TFII_TRAY_ICON_STATUS_SIZE_OUT_OF_RANGE,
        { destination in
          tfii_tray_icon_render(257, 0, 0, 0, TFII_TRAY_ICON_STATE_ACTIVE, destination, length)
        }
      ),
      (
        "short buffer", TFII_TRAY_ICON_STATUS_DESTINATION_LENGTH_MISMATCH,
        { destination in
          tfii_tray_icon_render(size, 0, 0, 0, TFII_TRAY_ICON_STATE_ACTIVE, destination, length - 1)
        }
      ),
      (
        "long buffer", TFII_TRAY_ICON_STATUS_DESTINATION_LENGTH_MISMATCH,
        { destination in
          tfii_tray_icon_render_template_mask(
            size, TFII_TRAY_ICON_STATE_ACTIVE, destination, length + 4)
        }
      ),
      (
        "colour over 24 bits", TFII_TRAY_ICON_STATUS_COLOUR_OUT_OF_RANGE,
        { destination in
          tfii_tray_icon_render(
            size, 0x0100_0000, 0, 0, TFII_TRAY_ICON_STATE_ACTIVE, destination, length)
        }
      ),
      (
        "unknown state", TFII_TRAY_ICON_STATUS_UNKNOWN_STATE,
        { destination in tfii_tray_icon_render(size, 0, 0, 0, 2, destination, length) }
      ),
      (
        "unknown template state", TFII_TRAY_ICON_STATUS_UNKNOWN_STATE,
        { destination in
          tfii_tray_icon_render_template_mask(size, UInt32.max, destination, length)
        }
      ),
    ]
    for (name, expected, misuse) in cases {
      let status = buffer.withUnsafeMutableBufferPointer { destination in
        misuse(destination.baseAddress!)
      }
      XCTAssertEqual(status, expected, name)
      XCTAssertTrue(buffer.allSatisfy { byte in byte == Self.untouched }, "\(name) wrote bytes")
    }
    XCTAssertEqual(
      tfii_tray_icon_render(size, 0, 0, 0, TFII_TRAY_ICON_STATE_ACTIVE, nil, length),
      TFII_TRAY_ICON_STATUS_NULL_DESTINATION)
    XCTAssertEqual(
      tfii_tray_icon_render_template_mask(size, TFII_TRAY_ICON_STATE_MUTED, nil, length),
      TFII_TRAY_ICON_STATUS_NULL_DESTINATION)
  }

  func testAScaleThatAsksForTooManyPixelsIsRefusedByNameNotClamped() {
    XCTAssertThrowsError(
      try TrayIconRenderer.menuBarImage(points: 18, scale: 15, style: .template, state: .active)
    ) { error in
      XCTAssertEqual(error as? TrayIconRenderFailure, .sizeOutOfRange(sizePixels: 270))
    }
    XCTAssertThrowsError(
      try TrayIconRenderer.menuBarImage(points: 18, scale: 0.25, style: .template, state: .active)
    ) { error in
      XCTAssertEqual(error as? TrayIconRenderFailure, .sizeOutOfRange(sizePixels: 5))
    }
  }

  func testMutedAndActiveDifferInPixelsForBothStyles() throws {
    let thyme = try PanelResources.loadBuiltInTheme(.thyme).get().theme
    for style in [TrayIconStyle(theme: thyme), .template] {
      let active = try TrayIconRenderer.pixels(sizePixels: 36, style: style, state: .active)
      let muted = try TrayIconRenderer.pixels(sizePixels: 36, style: style, state: .muted)
      XCTAssertNotEqual(active, muted)
    }
  }

  // MARK: The template image

  /// Suggestion: section 13 makes the icon a template with the System theme
  /// only. A user theme whose colours are `system` is also drawn as a
  /// template, a departure not recorded in IMPLEMENTATION_DEVIATIONS.md.
  func testOnlyTheSystemThemeIsDrawnAsATemplate() throws {
    let thymeText = try XCTUnwrap(
      String(data: try PanelResources.builtInThemeContents(.thyme), encoding: .utf8))
    let userText =
      thymeText
      .replacingOccurrences(of: "\"name\": \"Thyme\"", with: "\"name\": \"Platform Violet\"")
      .replacingOccurrences(of: "\"panel_fill\": \"#12131c\"", with: "\"panel_fill\": \"system\"")
    let userTheme = try ThemeLoader.loadUserTheme(fileContents: Data(userText.utf8)).get().theme
    XCTAssertNotEqual(TrayIconStyle(theme: userTheme), .template)
  }

  // MARK: The status item

  func testTheStatusItemShowsTheMutedStateAndSaysWhyForBothFaults() throws {
    let controller = UnseenWindows.statusItemController(target: TrayMenuTarget { _ in })
    defer { controller.remove() }
    let thyme = try PanelResources.loadBuiltInTheme(.thyme).get().theme
    let faults: [(DaemonLinkState, String)] = [
      (.unreachable(explanation: "Connection refused"), "Connection refused"),
      (
        .connected(providers: [
          ProviderSummary(
            providerId: try ProviderId("macos-windows"), displayName: try DisplayName("Windows"),
            sessions: try SessionSummaryList([
              SessionSummary(
                instanceLabel: try InstanceLabel("one"),
                status: .degraded(reason: .apiUnavailable, detail: nil))
            ]))
        ]), "a system interface is unavailable"
      ),
    ]
    for (linkState, reason) in faults {
      let presentation = TrayMenu.presentation(
        for: TrayMenuInputs(
          linkState: linkState, trigger: .standard, panelStyle: .native,
          themeNames: ["Thyme"], currentThemeName: "Thyme", startAtLogin: .off,
          standingProblems: []))
      controller.update(
        presentation: presentation, style: TrayIconStyle(theme: thyme), visible: true)
      XCTAssertEqual(controller.drawnState, .muted)
      let label = try XCTUnwrap(controller.button?.accessibilityLabel())
      XCTAssertTrue(label.hasPrefix("The fuck is it?"))
      XCTAssertTrue(label.contains(reason), "the accessible label does not say why")
      XCTAssertEqual(controller.button?.toolTip, label)
      XCTAssertEqual(controller.button?.image?.isTemplate, false)
    }
  }

  // MARK: The chord

  func testAChordThatCannotBeRegisteredIsRefusedNamingTheChord() throws {
    _ = NSApplication.shared
    let chord = try KeyChord(
      modifiers: [.control, .option, .shift, .command], key: .function19)
    let text = "control+option+shift+command+f19"
    let first = try ChordHotKey(chord: chord, configurationText: text, onPressed: {})
    defer { withExtendedLifetime(first) {} }
    XCTAssertThrowsError(try ChordHotKey(chord: chord, configurationText: text, onPressed: {})) {
      error in
      let failure = error as? TriggerRegistrationFailure
      XCTAssertNotNil(failure)
      XCTAssertTrue(failure?.text.contains(text) ?? false, "the refusal does not name the chord")
    }
  }

  // MARK: The font

  func testThymeUsesTheBundledJetBrainsMonoFromTheBundle() throws {
    let thyme = try PanelResources.loadBuiltInTheme(.thyme).get().theme
    let styleSheet = PanelStyleSheet(theme: thyme, preferences: .none)
    XCTAssertNil(styleSheet.fontProblem)
    XCTAssertEqual(styleSheet.queryFont.familyName, "JetBrains Mono")
    let fontURL =
      CTFontCopyAttribute(styleSheet.titleFont as CTFont, kCTFontURLAttribute)
      as? URL
    let bundled = try XCTUnwrap(PanelResources.fontFile)
    XCTAssertEqual(
      fontURL?.resolvingSymlinksInPath().path, bundled.resolvingSymlinksInPath().path,
      "the font in use is not the bundled file")
  }
}
