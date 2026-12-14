import AppKit
import TfiiPanelCore
import TfiiPanelInterface
import TfiiPanelModel
import XCTest

/// Token contrast for every text size, in every built in theme as the panel
/// draws it (section 13): Thyme from its own values, System from the
/// platform's colours, strengthened where they fall short (DP3), and sizes
/// in light and in dark.
@MainActor
final class ThemeContrastAtRunTimeTests: UnseenWindowsTestCase {
  private let appearances: [NSAppearance.Name] = [.aqua, .darkAqua]

  func testThymeFromTheBundleMeetsAAForEveryPairAndTextSize() throws {
    let thyme = try PanelResources.loadBuiltInTheme(.thyme).get()
    XCTAssertEqual(thyme.warnings, [])
    XCTAssertEqual(thyme.contrast.skipped, [])
    XCTAssertEqual(thyme.contrast.findings.count, ThemeContrast.pairs.count)
  }

  func testEverySystemTokenIsResolvedInEachAppearance() throws {
    let system = try PanelResources.loadBuiltInTheme(.system).get().theme
    for appearanceName in appearances {
      let appearance = try XCTUnwrap(NSAppearance(named: appearanceName))
      let report = PlatformTheme.contrast(of: system, in: appearance)
      XCTAssertEqual(report.skipped, [], appearanceName.rawValue)
    }
  }

  func testTheSystemThemeMeetsAAWithStrengthenedPlatformColoursInLightAndDark() throws {
    let system = try PanelResources.loadBuiltInTheme(.system).get().theme
    // Seen failing on 12 December 2026, macOS 27.2, with the platform's
    // colours as they are (secondary label 3.94:1 in light, tertiary label
    // 1.87:1 and 2.27:1, separator 1.24:1 and 1.44:1, white on the accent
    // 4.01:1). Strengthened since 13 December 2026, the author's decision
    // (IMPLEMENTATION_DEVIATIONS.md, DP3).
    for appearanceName in appearances {
      let appearance = try XCTUnwrap(NSAppearance(named: appearanceName))
      let report = PlatformTheme.contrast(of: system, in: appearance)
      XCTAssertEqual(
        report.warnings.map(\.description), [], "System theme in \(appearanceName.rawValue)")
      XCTAssertEqual(report.skipped, [], appearanceName.rawValue)
    }
  }

  func testThePanelDrawsTheSystemThemeInColoursThatMeetAAInLightAndDark() throws {
    // The colours the style sheet hands the views, read back as drawn in
    // each appearance, so the check above cannot pass while the panel
    // draws the platform's weaker colours.
    let system = try PanelResources.loadBuiltInTheme(.system).get().theme
    let styleSheet = PanelStyleSheet(theme: system, preferences: .none)
    for appearanceName in appearances {
      let appearance = try XCTUnwrap(NSAppearance(named: appearanceName))
      let drawn = Self.drawnColours(of: styleSheet, in: appearance)
      let report = ThemeContrast.check(
        system, platformColours: drawn,
        platformFontSizes: [
          .queryFontSize: Double(styleSheet.queryFont.pointSize),
          .titleFontSize: Double(styleSheet.titleFont.pointSize),
          .detailFontSize: Double(styleSheet.detailFont.pointSize),
        ])
      XCTAssertEqual(report.skipped, [], appearanceName.rawValue)
      XCTAssertEqual(
        report.warnings.map(\.description), [], "System theme drawn in \(appearanceName.rawValue)")
    }
  }

  func testTheSystemThemeStillFollowsLightAndDark() throws {
    let system = try PanelResources.loadBuiltInTheme(.system).get().theme
    let styleSheet = PanelStyleSheet(theme: system, preferences: .none)
    let light = Self.drawnColours(
      of: styleSheet, in: try XCTUnwrap(NSAppearance(named: .aqua)))
    let dark = Self.drawnColours(
      of: styleSheet, in: try XCTUnwrap(NSAppearance(named: .darkAqua)))
    let lightFill = try XCTUnwrap(light[.panelFill])
    let darkFill = try XCTUnwrap(dark[.panelFill])
    XCTAssertGreaterThan(
      ThemeContrast.relativeLuminance(of: lightFill), ThemeContrast.relativeLuminance(of: darkFill))
    // Text is dark on the light window and light on the dark one; the
    // platform's faint tertiary label was lighter in light than in dark.
    for tokenName in [ThemeTokenName.primaryText, .secondaryText, .dimText] {
      let lightColour = try XCTUnwrap(light[tokenName])
      let darkColour = try XCTUnwrap(dark[tokenName])
      XCTAssertLessThan(
        ThemeContrast.relativeLuminance(of: lightColour),
        ThemeContrast.relativeLuminance(of: darkColour),
        "\(tokenName.rawValue) is darker in light than in dark")
    }
  }

  func testThePanelsLayersFollowASwitchBetweenLightAndDarkWhileItIsOpen() throws {
    // The panel fill, the outline and the divider are layer colours, which
    // a layer keeps as resolved; they must be resolved again when the
    // panel's appearance changes, or dark text is left on a light fill.
    _ = NSApplication.shared
    let system = try PanelResources.loadBuiltInTheme(.system).get().theme
    let viewModel = PanelViewModel(client: FixedClient(results: []), log: PanelLog { _ in })
    let controller = PanelWindowController(
      viewModel: viewModel, styleSheet: PanelStyleSheet(theme: system, preferences: .none),
      announce: { _ in },
      makeSurface: { panel, queryField in
        KeyedWindowSurface(UnseenWindows.surface(panel: panel, queryField: queryField))
      })
    for appearanceName in [NSAppearance.Name.aqua, .darkAqua, .aqua] {
      let appearance = try XCTUnwrap(NSAppearance(named: appearanceName))
      controller.panel.appearance = appearance
      let expected = PlatformTheme.resolvedColours(of: system, in: appearance)
      let layers = try Self.layerColours(of: controller)
      XCTAssertEqual(layers.panelFill, expected[.panelFill], appearanceName.rawValue)
      XCTAssertEqual(layers.outline, expected[.outlineColour], appearanceName.rawValue)
      XCTAssertEqual(layers.divider, expected[.dividerColour], appearanceName.rawValue)
    }
  }

  /// The colours the panel's layers hold now: the background's fill and
  /// edge, and the divider, the one plain view on the background.
  private static func layerColours(of controller: PanelWindowController) throws -> (
    panelFill: ThemeColour?, outline: ThemeColour?, divider: ThemeColour?
  ) {
    let background = try XCTUnwrap(controller.panel.contentView?.subviews.first)
    let divider = try XCTUnwrap(
      background.subviews.first { view in type(of: view) == NSView.self })
    func colour(_ cgColor: CGColor?) -> ThemeColour? {
      guard let cgColor, let srgb = NSColor(cgColor: cgColor)?.usingColorSpace(.sRGB) else {
        return nil
      }
      func channel(_ value: CGFloat) -> UInt8 { UInt8((value * 255).rounded()) }
      return ThemeColour(
        red: channel(srgb.redComponent), green: channel(srgb.greenComponent),
        blue: channel(srgb.blueComponent))
    }
    return (
      colour(background.layer?.backgroundColor), colour(background.layer?.borderColor),
      colour(divider.layer?.backgroundColor)
    )
  }

  func testRememberedStrengtheningsAreKeptApartByEveryPlatformColourTheAccentIncluded() {
    let memory = PlatformTheme.StrengtheningMemory()
    let blue = ThemeColour(red: 0x00, green: 0x7a, blue: 0xff)
    let yellow = ThemeColour(red: 0xff, green: 0xc6, blue: 0x00)
    let window = ThemeColour(red: 0xff, green: 0xff, blue: 0xff)
    let withBlue: [ThemeTokenName: ThemeColour] = [.panelFill: window, .selectionFill: blue]
    let withYellow: [ThemeTokenName: ThemeColour] = [.panelFill: window, .selectionFill: yellow]
    memory.remember([.selectionFill: blue], for: withBlue)
    XCTAssertNil(memory.colours(for: withYellow), "another accent is never answered from memory")
    memory.remember([.selectionFill: yellow], for: withYellow)
    XCTAssertEqual(memory.colours(for: withBlue), [.selectionFill: blue])
    XCTAssertEqual(memory.colours(for: withYellow), [.selectionFill: yellow])
  }

  func testAStyleSheetDrawsTheAccentThatIsCurrentNotOneItRemembered() throws {
    // The same style sheet resolved under two accents, through the same
    // memory, gives the selection each accent's own strengthened shade.
    let system = try PanelResources.loadBuiltInTheme(.system).get().theme
    let memory = PlatformTheme.StrengtheningMemory()
    let aqua = try XCTUnwrap(NSAppearance(named: .aqua))
    let first = PlatformTheme.resolvedColours(
      of: system, in: aqua, remembering: memory,
      accent: NSColor(srgbRed: 0, green: 0x7a / 255, blue: 1, alpha: 1))
    let second = PlatformTheme.resolvedColours(
      of: system, in: aqua, remembering: memory,
      accent: NSColor(srgbRed: 1, green: 0xc6 / 255, blue: 0, alpha: 1))
    XCTAssertNotEqual(first[.selectionFill], second[.selectionFill])
    XCTAssertEqual(
      second[.selectionFill],
      PlatformTheme.resolvedColours(
        of: system, in: aqua, accent: NSColor(srgbRed: 1, green: 0xc6 / 255, blue: 0, alpha: 1))[
          .selectionFill])
  }

  /// Each colour of a style sheet as it comes out painted in the appearance:
  /// one sRGB pixel filled with what lies beneath it and then the colour,
  /// so a translucent colour is read as the eye sees it.
  private static func drawnColours(of styleSheet: PanelStyleSheet, in appearance: NSAppearance)
    -> [ThemeTokenName: ThemeColour]
  {
    let drawnOnPanel: [ThemeTokenName: NSColor] = [
      .primaryText: styleSheet.primaryText, .secondaryText: styleSheet.secondaryText,
      .dimText: styleSheet.dimText, .dividerColour: styleSheet.divider,
      .outlineColour: styleSheet.outline, .selectionFill: styleSheet.selectionFill,
    ]
    var colours: [ThemeTokenName: ThemeColour] = [:]
    appearance.performAsCurrentDrawingAppearance {
      colours[.panelFill] = paintedPixel(layers: [styleSheet.panelFill])
      for (tokenName, colour) in drawnOnPanel {
        colours[tokenName] = paintedPixel(layers: [styleSheet.panelFill, colour])
      }
      colours[.selectionText] = paintedPixel(layers: [
        styleSheet.panelFill, styleSheet.selectionFill, styleSheet.selectionText,
      ])
    }
    return colours
  }

  /// One pixel of an sRGB bitmap, white beneath, painted with each layer in
  /// turn over the last.
  private static func paintedPixel(layers: [NSColor]) -> ThemeColour? {
    var pixel: [UInt8] = [0, 0, 0, 0]
    let painted = pixel.withUnsafeMutableBytes { bytes -> Bool in
      guard
        let sRGB = CGColorSpace(name: CGColorSpace.sRGB),
        let context = CGContext(
          data: bytes.baseAddress, width: 1, height: 1, bitsPerComponent: 8, bytesPerRow: 4,
          space: sRGB, bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)
      else { return false }
      let whole = CGRect(x: 0, y: 0, width: 1, height: 1)
      context.setFillColor(CGColor(srgbRed: 1, green: 1, blue: 1, alpha: 1))
      context.fill(whole)
      for layer in layers {
        context.setFillColor(layer.cgColor)
        context.fill(whole)
      }
      return true
    }
    guard painted else { return nil }
    return ThemeColour(red: pixel[0], green: pixel[1], blue: pixel[2])
  }

  func testIncreasedContrastOrReducedTransparencyTurnsTheGlowOff() throws {
    let thyme = try PanelResources.loadBuiltInTheme(.thyme).get().theme
    XCTAssertGreaterThan(thyme.glow.strength, 0)
    for preferences in [
      ThemeAccessibilityPreferences(increasedContrast: true, reducedTransparency: false),
      ThemeAccessibilityPreferences(increasedContrast: false, reducedTransparency: true),
    ] {
      let drawn = PanelStyleSheet(theme: thyme, preferences: preferences)
      XCTAssertEqual(drawn.glowOpacity, 0)
      XCTAssertGreaterThanOrEqual(drawn.outlineWidth, 1)
    }
    let unchanged = PanelStyleSheet(theme: thyme, preferences: .none)
    XCTAssertEqual(unchanged.glowOpacity, 0.4, accuracy: 0.0001)
  }
}
