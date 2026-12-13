// The tray icon (section 13, Tray icon), drawn by shared/rust/tfii-tray-icon
// through the C ABI of tfii-drawn-panel-ffi. The library checks every
// argument and returns a status; each status is mapped here to a failure
// that names it, and nothing is drawn from a buffer the library refused to
// write.

import AppKit
import CTfiiDrawnPanelFFI
import TfiiPanelCore
import TfiiPanelModel

// The Rust library of this build's profile, so a release app never carries
// the debug library (scripts/check-release-link.sh).
#if DEBUG
  import CTfiiDrawnPanelFFIDebugLink
#else
  import CTfiiDrawnPanelFFIReleaseLink
#endif

/// The three theme colours the icon is drawn in.
public struct TrayIconColours: Equatable, Sendable {
  public let panelFill: ThemeColour
  public let outline: ThemeColour
  public let primaryText: ThemeColour

  public init(panelFill: ThemeColour, outline: ThemeColour, primaryText: ThemeColour) {
    self.panelFill = panelFill
    self.outline = outline
    self.primaryText = primaryText
  }

  /// The theme's colours, a `system` one resolved to the platform's own in
  /// the given appearance, as the panel resolves it.
  @MainActor
  public init(theme: Theme, appearance: NSAppearance) {
    func resolved(_ setting: ThemeSetting<ThemeColour>, _ tokenName: ThemeTokenName)
      -> ThemeColour
    {
      if case .specified(let colour) = setting { return colour }
      return PlatformTheme.resolvedColour(tokenName, of: theme, in: appearance)
    }
    self.init(
      panelFill: resolved(theme.panelFill, .panelFill),
      outline: resolved(theme.outline.colour, .outlineColour),
      primaryText: resolved(theme.primaryText, .primaryText))
  }
}

public enum TrayIconStyle: Equatable, Sendable {
  /// Drawn in the theme's colours, which macOS keeps as they are.
  case coloured(TrayIconColours)
  /// The interrobang alone as a template image, which macOS draws in the
  /// menu bar's own colours: the System theme's icon (section 13).
  case template

  /// The System theme draws a template; every other theme its own colours,
  /// as section 13 says, a `system` colour in a user theme being the
  /// platform's colour in the given appearance (the menu bar's, by default
  /// the app's).
  @MainActor
  public init(theme: Theme, appearance: NSAppearance? = nil) {
    if theme.name == BuiltInTheme.system.name {
      self = .template
    } else {
      self = .coloured(
        TrayIconColours(
          theme: theme,
          appearance: appearance ?? NSApplication.shared.effectiveAppearance))
    }
  }
}

/// Why no icon was drawn, one case per status the library returns.
public enum TrayIconRenderFailure: Error, Equatable, Sendable {
  case sizeOutOfRange(sizePixels: Int)
  case nullDestination
  case destinationLengthMismatch
  case colourOutOfRange
  case unknownState
  /// A fault inside the library, caught before it could cross the ABI.
  case internalFailure
  /// A status this panel does not know, so the header and the panel differ.
  case unknownStatus(Int32)
  case imageNotCreated
}

public enum TrayIconRenderer {
  public static let minimumPixels = Int(TFII_TRAY_ICON_MINIMUM_PIXELS)
  public static let maximumPixels = Int(TFII_TRAY_ICON_MAXIMUM_PIXELS)

  /// The icon's pixels: square, top row first, premultiplied blue, green,
  /// red and alpha, as the header documents.
  public static func pixels(sizePixels: Int, style: TrayIconStyle, state: TrayIconState)
    throws(TrayIconRenderFailure) -> [UInt8]
  {
    // Refused here by the library's own bounds before any conversion, so a
    // size beyond UInt32 cannot wrap into range.
    guard (minimumPixels...maximumPixels).contains(sizePixels) else {
      throw .sizeOutOfRange(sizePixels: sizePixels)
    }
    let size = UInt32(sizePixels)
    let length = tfii_tray_icon_buffer_length(size)
    var buffer = [UInt8](repeating: 0, count: length)
    let stateValue = state == .muted ? TFII_TRAY_ICON_STATE_MUTED : TFII_TRAY_ICON_STATE_ACTIVE
    let status: Int32 = buffer.withUnsafeMutableBufferPointer { destination in
      // Sound: the destination is a live array of exactly `length` bytes,
      // owned by this call and used by nothing else while the library
      // writes it, as the header requires.
      switch style {
      case .coloured(let colours):
        return tfii_tray_icon_render(
          size, packed(colours.panelFill), packed(colours.outline), packed(colours.primaryText),
          stateValue, destination.baseAddress, length)
      case .template:
        return tfii_tray_icon_render_template_mask(
          size, stateValue, destination.baseAddress, length)
      }
    }
    if let failure = failure(forStatus: status, sizePixels: sizePixels) {
      throw failure
    }
    return buffer
  }

  /// The scales every menu bar image carries whatever the display: a Mac
  /// can have a 1x and a 2x display at once, with the menu bar on each.
  public static let menuBarScales: [Double] = [1, 2]

  /// The icon as the menu bar shows it: `points` square, marked as a
  /// template for the System theme only. It carries pixels drawn at 1x and
  /// at 2x, and at the display's own `scale` when that is neither, so
  /// AppKit picks the one drawn for whichever display it is shown on and
  /// never scales another; the display's scale is drawn first, so a scale
  /// out of range is refused by name.
  public static func menuBarImage(
    points: Int, scale: Double, style: TrayIconStyle, state: TrayIconState
  ) throws(TrayIconRenderFailure) -> NSImage {
    let pointSize = NSSize(width: points, height: points)
    let image = NSImage(size: pointSize)
    var drawnPixelSizes: Set<Int> = []
    for eachScale in [scale] + menuBarScales {
      let sizePixels = Int((Double(points) * eachScale).rounded())
      guard drawnPixelSizes.insert(sizePixels).inserted else { continue }
      let representation = NSBitmapImageRep(
        cgImage: try cgImage(sizePixels: sizePixels, style: style, state: state))
      representation.size = pointSize
      image.addRepresentation(representation)
    }
    image.isTemplate = style == .template
    return image
  }

  /// The icon's pixels at one size as an image, its bytes as written.
  private static func cgImage(sizePixels: Int, style: TrayIconStyle, state: TrayIconState)
    throws(TrayIconRenderFailure) -> CGImage
  {
    let bytes = try pixels(sizePixels: sizePixels, style: style, state: state)
    guard let provider = CGDataProvider(data: Data(bytes) as CFData),
      let cgImage = CGImage(
        width: sizePixels, height: sizePixels, bitsPerComponent: 8, bitsPerPixel: 32,
        bytesPerRow: sizePixels * Int(TFII_TRAY_ICON_BYTES_PER_PIXEL),
        space: CGColorSpace(name: CGColorSpace.sRGB) ?? CGColorSpaceCreateDeviceRGB(),
        bitmapInfo: CGBitmapInfo(
          rawValue: CGBitmapInfo.byteOrder32Little.rawValue
            | CGImageAlphaInfo.premultipliedFirst.rawValue),
        provider: provider, decode: nil, shouldInterpolate: false, intent: .defaultIntent)
    else {
      throw .imageNotCreated
    }
    return cgImage
  }

  private static func packed(_ colour: ThemeColour) -> UInt32 {
    UInt32(colour.red) << 16 | UInt32(colour.green) << 8 | UInt32(colour.blue)
  }

  /// The failure a status from the library names, or nil for success.
  static func failure(forStatus status: Int32, sizePixels: Int) -> TrayIconRenderFailure? {
    switch status {
    case TFII_TRAY_ICON_STATUS_OK: nil
    case TFII_TRAY_ICON_STATUS_NULL_DESTINATION: .nullDestination
    case TFII_TRAY_ICON_STATUS_SIZE_OUT_OF_RANGE: .sizeOutOfRange(sizePixels: sizePixels)
    case TFII_TRAY_ICON_STATUS_DESTINATION_LENGTH_MISMATCH: .destinationLengthMismatch
    case TFII_TRAY_ICON_STATUS_COLOUR_OUT_OF_RANGE: .colourOutOfRange
    case TFII_TRAY_ICON_STATUS_UNKNOWN_STATE: .unknownState
    case TFII_TRAY_ICON_STATUS_INTERNAL_FAILURE: .internalFailure
    default: .unknownStatus(status)
    }
  }
}
