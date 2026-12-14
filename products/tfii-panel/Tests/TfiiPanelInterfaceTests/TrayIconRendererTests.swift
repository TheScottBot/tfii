import AppKit
import CTfiiDrawnPanelFFI
import CoreGraphics
import Foundation
import ImageIO
import TfiiPanelCore
@testable import TfiiPanelInterface
import TfiiPanelModel
import XCTest

/// The Swift side of the tray icon's C ABI: sizes, statuses, and the pixels
/// compared with the renderer's own golden images, so the colours and the
/// buffer's layout are proven to cross the boundary intact.
@MainActor
final class TrayIconRendererTests: UnseenWindowsTestCase {
  private static var goldenDirectory: URL {
    var directory = URL(fileURLWithPath: #filePath)
    for _ in 0..<5 {
      directory.deleteLastPathComponent()
    }
    return directory.appendingPathComponent("shared/rust/tfii-tray-icon/testdata/golden")
  }

  private static let goldenSizes = [16, 18, 22, 32, 44]

  private func thymeColours() throws -> TrayIconColours {
    let thyme = try PanelResources.loadBuiltInTheme(.thyme).get().theme
    return TrayIconColours(theme: thyme, appearance: try XCTUnwrap(NSAppearance(named: .aqua)))
  }

  /// A golden image's straight RGBA bytes, premultiplied, as the renderer
  /// writes them.
  private func goldenPremultipliedRGBA(_ name: String) throws -> [UInt8] {
    let url = Self.goldenDirectory.appendingPathComponent("\(name).png")
    let source = try XCTUnwrap(CGImageSourceCreateWithURL(url as CFURL, nil))
    let image = try XCTUnwrap(CGImageSourceCreateImageAtIndex(source, 0, nil))
    let bytes = try XCTUnwrap(image.dataProvider?.data as Data?)
    XCTAssertEqual(image.bitsPerPixel, 32)
    var premultiplied: [UInt8] = []
    premultiplied.reserveCapacity(bytes.count)
    for pixelStart in stride(from: 0, to: bytes.count, by: 4) {
      let alpha = Int(bytes[pixelStart + 3])
      for channel in 0..<3 {
        premultiplied.append(UInt8((Int(bytes[pixelStart + channel]) * alpha + 127) / 255))
      }
      premultiplied.append(UInt8(alpha))
    }
    return premultiplied
  }

  /// The renderer's blue, green, red, alpha order as red, green, blue, alpha.
  private func rgbaFromBGRA(_ bgra: [UInt8]) -> [UInt8] {
    var rgba = bgra
    for pixelStart in stride(from: 0, to: bgra.count, by: 4) {
      rgba[pixelStart] = bgra[pixelStart + 2]
      rgba[pixelStart + 2] = bgra[pixelStart]
    }
    return rgba
  }

  private func assertClose(
    _ rendered: [UInt8], _ golden: [UInt8], _ name: String, file: StaticString = #filePath,
    line: UInt = #line
  ) {
    XCTAssertEqual(rendered.count, golden.count, name, file: file, line: line)
    // Within two steps: one for the golden comparison's own allowance and
    // one for premultiplying the golden's straight bytes here.
    let differing = zip(rendered, golden).filter { renderedByte, goldenByte in
      abs(Int(renderedByte) - Int(goldenByte)) > 2
    }.count
    XCTAssertEqual(differing, 0, "\(name): \(differing) bytes differ", file: file, line: line)
  }

  func testTheThymeIconMatchesTheRenderersGoldenImagesActiveAndMuted() throws {
    let colours = try thymeColours()
    for size in Self.goldenSizes {
      for (state, stateName) in [(TrayIconState.active, "active"), (.muted, "muted")] {
        let rendered = try TrayIconRenderer.pixels(
          sizePixels: size, style: .coloured(colours), state: state)
        assertClose(
          rgbaFromBGRA(rendered), try goldenPremultipliedRGBA("thyme_\(stateName)_\(size)"),
          "thyme \(stateName) \(size)")
      }
    }
  }

  func testTheTemplateMaskMatchesTheRenderersGoldenImagesActiveAndMuted() throws {
    for size in Self.goldenSizes {
      for (state, stateName) in [(TrayIconState.active, "active"), (.muted, "muted")] {
        let rendered = try TrayIconRenderer.pixels(sizePixels: size, style: .template, state: state)
        assertClose(
          rgbaFromBGRA(rendered), try goldenPremultipliedRGBA("template_\(stateName)_\(size)"),
          "template \(stateName) \(size)")
      }
    }
  }

  func testAPlantedChangeOfOneColourIsSeenByTheComparison() throws {
    let colours = try thymeColours()
    let planted = TrayIconColours(
      panelFill: colours.panelFill, outline: colours.outline,
      primaryText: ThemeColour(
        red: colours.primaryText.red, green: 0, blue: colours.primaryText.blue))
    let rendered = try TrayIconRenderer.pixels(
      sizePixels: 22, style: .coloured(planted), state: .active)
    let golden = try goldenPremultipliedRGBA("thyme_active_22")
    let differing = zip(rgbaFromBGRA(rendered), golden).filter { renderedByte, goldenByte in
      abs(Int(renderedByte) - Int(goldenByte)) > 2
    }.count
    XCTAssertGreaterThan(differing, 0)
  }

  func testSizesOutsideEightTo256AreRefusedByName() {
    for size in [0, 7, 257, 100_000] {
      XCTAssertThrowsError(
        try TrayIconRenderer.pixels(sizePixels: size, style: .template, state: .active)
      ) { error in
        XCTAssertEqual(error as? TrayIconRenderFailure, .sizeOutOfRange(sizePixels: size))
      }
    }
    XCTAssertNoThrow(try TrayIconRenderer.pixels(sizePixels: 8, style: .template, state: .active))
    XCTAssertNoThrow(
      try TrayIconRenderer.pixels(sizePixels: 256, style: .template, state: .active))
  }

  /// Each status the library returns is its own failure: a fault caught
  /// inside the library is named as one, never taken for a status the
  /// panel does not know.
  func testEachLibraryStatusIsItsOwnFailureAFaultInsideTheLibraryIncluded() {
    let expected: [(Int32, TrayIconRenderFailure)] = [
      (TFII_TRAY_ICON_STATUS_NULL_DESTINATION, .nullDestination),
      (TFII_TRAY_ICON_STATUS_SIZE_OUT_OF_RANGE, .sizeOutOfRange(sizePixels: 300)),
      (TFII_TRAY_ICON_STATUS_DESTINATION_LENGTH_MISMATCH, .destinationLengthMismatch),
      (TFII_TRAY_ICON_STATUS_COLOUR_OUT_OF_RANGE, .colourOutOfRange),
      (TFII_TRAY_ICON_STATUS_UNKNOWN_STATE, .unknownState),
      (TFII_TRAY_ICON_STATUS_INTERNAL_FAILURE, .internalFailure),
      (99, .unknownStatus(99)),
    ]
    for (status, failure) in expected {
      XCTAssertEqual(TrayIconRenderer.failure(forStatus: status, sizePixels: 300), failure)
    }
    XCTAssertNil(TrayIconRenderer.failure(forStatus: TFII_TRAY_ICON_STATUS_OK, sizePixels: 300))
  }

  func testTheImageIsATemplateOnlyWithTheSystemTheme() throws {
    let system = try PanelResources.loadBuiltInTheme(.system).get().theme
    let thyme = try PanelResources.loadBuiltInTheme(.thyme).get().theme
    XCTAssertEqual(TrayIconStyle(theme: system), .template)
    XCTAssertEqual(TrayIconStyle(theme: thyme), .coloured(try thymeColours()))
    // A user theme with a `system` colour is drawn in colour too, the
    // platform's colour standing in: only System is a template.
    let thymeText = try XCTUnwrap(
      String(data: try PanelResources.builtInThemeContents(.thyme), encoding: .utf8))
    let platformFilled = try ThemeLoader.loadUserTheme(
      fileContents: Data(
        thymeText
          .replacingOccurrences(of: "\"name\": \"Thyme\"", with: "\"name\": \"Platform\"")
          .replacingOccurrences(of: "\"outline_colour\": \"#f59ef3\"", with: "\"outline_colour\": \"system\"")
          .utf8)
    ).get().theme
    guard case .coloured(let colours) = TrayIconStyle(theme: platformFilled) else {
      return XCTFail("a user theme with a system colour was drawn as a template")
    }
    XCTAssertEqual(colours.panelFill, ThemeColour(red: 0x12, green: 0x13, blue: 0x1c))
    let templateImage = try TrayIconRenderer.menuBarImage(
      points: 18, scale: 2, style: .template, state: .active)
    XCTAssertTrue(templateImage.isTemplate)
    XCTAssertEqual(templateImage.size, NSSize(width: 18, height: 18))
    let colouredImage = try TrayIconRenderer.menuBarImage(
      points: 18, scale: 2, style: .coloured(try thymeColours()), state: .muted)
    XCTAssertFalse(colouredImage.isTemplate)
    XCTAssertEqual(Set(colouredImage.representations.map(\.pixelsWide)), [18, 36])
  }

  /// The pixels a representation of the image holds, as the renderer wrote
  /// them.
  private func representedPixels(_ representation: NSImageRep) throws -> [UInt8] {
    let bitmap = try XCTUnwrap(representation as? NSBitmapImageRep)
    let data = try XCTUnwrap(bitmap.cgImage?.dataProvider?.data as Data?)
    return [UInt8](data)
  }

  /// A Mac can have a 1x and a 2x display at once, and the menu bar is on
  /// each of them, so the image carries both whatever display the panel
  /// started on, and the display's own scale when it is neither: no test
  /// or user depends on the scale of this machine's screen.
  func testTheMenuBarImageCarriesOneAndTwoTimesPixelsWhateverTheDisplaysScale() throws {
    let colours = try thymeColours()
    for (scale, expectedPixelWidths) in [(1.0, [18, 36]), (2.0, [18, 36]), (3.0, [18, 36, 54])] {
      for style in [TrayIconStyle.template, .coloured(colours)] {
        let image = try TrayIconRenderer.menuBarImage(
          points: 18, scale: scale, style: style, state: .active)
        XCTAssertEqual(image.size, NSSize(width: 18, height: 18))
        XCTAssertEqual(
          image.representations.map(\.pixelsWide).sorted(), expectedPixelWidths,
          "scale \(scale), \(style)")
        for representation in image.representations {
          XCTAssertEqual(representation.size, NSSize(width: 18, height: 18))
          XCTAssertEqual(representation.pixelsHigh, representation.pixelsWide)
          XCTAssertEqual(
            try representedPixels(representation),
            try TrayIconRenderer.pixels(
              sizePixels: representation.pixelsWide, style: style, state: .active),
            "scale \(scale), \(representation.pixelsWide) pixels drawn at their own size")
        }
      }
    }
  }
}
