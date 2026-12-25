// The drawn panel's frames (section 13, WD21), drawn by
// shared/rust/tfii-drawn-panel through the C ABI of tfii-drawn-panel-ffi,
// and the fonts they are drawn from, found through CoreText. The library
// checks every argument and returns a status; each status is mapped here to
// a failure that names it, and no frame is shown from a buffer the library
// refused to write.

import AppKit
import CTfiiDrawnPanelFFI
import CoreText
import TfiiPanelCore
import TfiiPanelModel

// The Rust library of this build's profile, so a release app never carries
// the debug library (scripts/check-release-link.sh).
#if DEBUG
  import CTfiiDrawnPanelFFIDebugLink
#else
  import CTfiiDrawnPanelFFIReleaseLink
#endif

/// Why no frame was drawn, or no font found, with the library's status.
public struct DrawnPanelFailure: Error, Equatable, Sendable {
  public let status: Int32
  public let explanation: String

  init(status: Int32) {
    self.status = status
    explanation =
      "The drawn panel could not be drawn: \(Self.statusText(status)) (status \(status))"
  }

  init(status: Int32, explanation: String) {
    self.status = status
    self.explanation = explanation
  }

  /// The failure's category, for the log, which never holds the
  /// explanation's free text (datum 0.15).
  public var category: String { Self.statusCategory(status) }

  static func statusCategory(_ status: Int32) -> String {
    switch status {
    case TFII_DRAWN_PANEL_STATUS_NULL_ARGUMENT: "null_argument"
    case TFII_DRAWN_PANEL_STATUS_THEME_TOKEN_OUT_OF_RANGE: "theme_token_out_of_range"
    case TFII_DRAWN_PANEL_STATUS_COLOUR_OUT_OF_RANGE: "colour_out_of_range"
    case TFII_DRAWN_PANEL_STATUS_SCALE_OUT_OF_RANGE: "scale_out_of_range"
    case TFII_DRAWN_PANEL_STATUS_TEXT_TOO_LONG: "text_too_long"
    case TFII_DRAWN_PANEL_STATUS_TOO_MANY_ROWS: "too_many_rows"
    case TFII_DRAWN_PANEL_STATUS_TOO_MANY_NOTICES: "too_many_notices"
    case TFII_DRAWN_PANEL_STATUS_TOO_MANY_FALLBACK_FONTS: "too_many_fallback_fonts"
    case TFII_DRAWN_PANEL_STATUS_SELECTED_ROW_OUT_OF_RANGE: "selected_row_out_of_range"
    case TFII_DRAWN_PANEL_STATUS_ICON_SIZE_MISMATCH: "icon_size_mismatch"
    case TFII_DRAWN_PANEL_STATUS_PRIMARY_FONT_UNREADABLE: "theme_font_unreadable"
    case TFII_DRAWN_PANEL_STATUS_DESTINATION_LENGTH_MISMATCH: "destination_length_mismatch"
    case TFII_DRAWN_PANEL_STATUS_TEXT_NOT_UTF8: "text_not_utf8"
    case TFII_DRAWN_PANEL_STATUS_NO_FONTS: "no_fonts"
    case TFII_DRAWN_PANEL_STATUS_FACE_NOT_FOUND: "face_not_found"
    case TFII_DRAWN_PANEL_STATUS_INTERNAL_FAILURE: "internal_failure"
    default: "unknown_status"
    }
  }

  static func statusText(_ status: Int32) -> String {
    switch status {
    case TFII_DRAWN_PANEL_STATUS_NULL_ARGUMENT: "an argument was missing"
    case TFII_DRAWN_PANEL_STATUS_THEME_TOKEN_OUT_OF_RANGE: "a theme size is out of range"
    case TFII_DRAWN_PANEL_STATUS_COLOUR_OUT_OF_RANGE: "a theme colour is out of range"
    case TFII_DRAWN_PANEL_STATUS_SCALE_OUT_OF_RANGE: "the display's scale is out of range"
    case TFII_DRAWN_PANEL_STATUS_TEXT_TOO_LONG: "a text is too long"
    case TFII_DRAWN_PANEL_STATUS_TOO_MANY_ROWS: "there are too many results"
    case TFII_DRAWN_PANEL_STATUS_TOO_MANY_NOTICES: "there are too many notices"
    case TFII_DRAWN_PANEL_STATUS_TOO_MANY_FALLBACK_FONTS: "there are too many fallback fonts"
    case TFII_DRAWN_PANEL_STATUS_SELECTED_ROW_OUT_OF_RANGE: "the selection is not a result"
    case TFII_DRAWN_PANEL_STATUS_ICON_SIZE_MISMATCH: "an icon is the wrong size"
    case TFII_DRAWN_PANEL_STATUS_PRIMARY_FONT_UNREADABLE: "the theme's font could not be read"
    case TFII_DRAWN_PANEL_STATUS_DESTINATION_LENGTH_MISMATCH: "the frame buffer is the wrong size"
    case TFII_DRAWN_PANEL_STATUS_TEXT_NOT_UTF8: "a text is not UTF-8"
    case TFII_DRAWN_PANEL_STATUS_NO_FONTS: "no font was given"
    case TFII_DRAWN_PANEL_STATUS_FACE_NOT_FOUND: "a font face was not found"
    case TFII_DRAWN_PANEL_STATUS_INTERNAL_FAILURE: "the drawing library failed inside"
    default: "the library returned a status this panel does not know"
    }
  }
}

/// The font files a frame is drawn from, mapped rather than read, so a
/// large font such as `Apple Color Emoji` is never copied: the theme's font,
/// then CoreText's cascade list for it, then any font CoreText picks for a
/// character none of those draws. Each file is mapped once, and all are let
/// go with the panel's other buffers on dismissal.
@MainActor
public final class DrawnPanelFontFiles {
  /// The library's bound on fallback fonts.
  static let maximumFallbacks = 64

  private let primaryFont: CTFont
  /// Each file mapped, by path, kept alive while the fonts point into it.
  private var mappedFiles: [String: NSData] = [:]
  private(set) var fonts: [TfiiDrawnPanelFont] = []
  /// The fonts as CoreText has them, in the same order, to ask which
  /// characters each draws.
  private var coreTextFonts: [CTFont] = []
  private var seenFaces: Set<String> = []
  /// Characters already found in a font, or found in none.
  private var checkedScalars: Set<UInt32> = []
  /// Each fallback's PostScript name, in the order they are tried.
  public private(set) var fallbackPostScriptNames: [String] = []

  private init(primaryFont: CTFont) {
    self.primaryFont = primaryFont
  }

  /// The bytes mapped, of which only the pages read are in memory.
  public var mappedBytes: Int {
    mappedFiles.values.reduce(0) { total, file in total + file.length }
  }

  /// The font's own file, and the files of the fonts CoreText falls back to
  /// for it in the user's languages.
  public static func load(
    for font: NSFont, languages: [String] = Locale.preferredLanguages
  ) -> Result<DrawnPanelFontFiles, DrawnPanelFailure> {
    let files = DrawnPanelFontFiles(primaryFont: font as CTFont)
    let primaryName = CTFontCopyPostScriptName(files.primaryFont) as String
    guard files.add(files.primaryFont) else {
      return .failure(
        DrawnPanelFailure(
          status: TFII_DRAWN_PANEL_STATUS_PRIMARY_FONT_UNREADABLE,
          explanation:
            "The drawn panel could not read the file of the font \(primaryName), so the native panel is shown"
        ))
    }
    let cascade =
      CTFontCopyDefaultCascadeListForLanguages(files.primaryFont, languages as CFArray)
      as? [CTFontDescriptor] ?? []
    for descriptor in cascade where files.fallbackPostScriptNames.count < maximumFallbacks {
      // An entry naming a system alias, such as the Japanese system font,
      // has no file of its own and is skipped here: the characters it
      // would draw are found by `cover(_:)`.
      _ = files.add(
        CTFontCreateWithFontDescriptor(descriptor, CTFontGetSize(files.primaryFont), nil))
    }
    return .success(files)
  }

  /// Adds every font CoreText picks for a character of the text that no
  /// font held draws, while the bound allows. Returns whether a font was
  /// added.
  @discardableResult
  func cover(_ text: String) -> Bool {
    var added = false
    for scalar in text.unicodeScalars where !checkedScalars.contains(scalar.value) {
      checkedScalars.insert(scalar.value)
      let properties = scalar.properties
      guard !properties.isWhitespace, !properties.isVariationSelector,
        !properties.isDefaultIgnorableCodePoint, properties.generalCategory != .control,
        properties.generalCategory != .nonspacingMark
      else { continue }
      let units = Array(String(scalar).utf16)
      let drawn = coreTextFonts.contains { font in
        var glyphs = [CGGlyph](repeating: 0, count: units.count)
        return CTFontGetGlyphsForCharacters(font, units, &glyphs, units.count)
      }
      guard !drawn, fallbackPostScriptNames.count < Self.maximumFallbacks else { continue }
      let found = CTFontCreateForString(
        primaryFont, String(scalar) as CFString, CFRange(location: 0, length: units.count))
      added = add(found) || added
    }
    return added
  }

  /// Maps a font's file and finds its face; returns whether it was added.
  private func add(_ font: CTFont) -> Bool {
    let name = CTFontCopyPostScriptName(font) as String
    guard let url = CTFontCopyAttribute(font, kCTFontURLAttribute) as? URL else { return false }
    let path = url.path
    guard seenFaces.insert("\(path)#\(name)").inserted else { return false }
    let file: NSData
    if let known = mappedFiles[path] {
      file = known
    } else {
      guard let opened = try? NSData(contentsOf: url, options: .alwaysMapped) else {
        return false
      }
      mappedFiles[path] = opened
      file = opened
    }
    let bytes = file.bytes.assumingMemoryBound(to: UInt8.self)
    var faceIndex: UInt32 = 0
    let status = Array(name.utf8).withUnsafeBufferPointer { nameBytes in
      tfii_drawn_panel_face_index(
        bytes, file.length, nameBytes.baseAddress, nameBytes.count, &faceIndex)
    }
    guard status == TFII_DRAWN_PANEL_STATUS_OK else { return false }
    if !fonts.isEmpty {
      fallbackPostScriptNames.append(name)
    }
    fonts.append(TfiiDrawnPanelFont(bytes: bytes, length: file.length, face_index: faceIndex))
    coreTextFonts.append(font)
    return true
  }
}

/// One result as the drawn panel shows it.
struct DrawnPanelRowContent {
  let title: String
  let detail: String
  /// The line under the detail line; empty for a row of two lines.
  let neighbours: String
  let unavailable: Bool
  /// Premultiplied BGRA, `iconSidePixels` square, or nil for no icon.
  let iconPixels: [UInt8]?
}

/// Everything one frame shows.
struct DrawnPanelContent {
  /// The typed text before the marked text: all of it unless a word within
  /// it is reconverted.
  let query: String
  /// What an input method is composing, drawn underlined.
  let markedText: String
  /// The typed text after the marked text, drawn after it, not underlined;
  /// the caret stands at the end of the marked text.
  let queryAfterMarked: String
  let placeholder: String
  let resultCount: String
  let rows: [DrawnPanelRowContent]
  let iconSidePixels: UInt32
  let selectedRow: Int?
  let scrollAnchorRow: Int
  let notices: [String]
}

/// A frame drawn: the image for the layer, and where everything is.
struct DrawnPanelFrame {
  let image: CGImage
  let report: TfiiDrawnPanelReport
  let pixelBytes: Int
}

/// The Rust renderer, holding its glyph images and background between
/// frames until released.
@MainActor
final class DrawnPanelRenderer {
  private nonisolated(unsafe) let renderer: OpaquePointer?

  init() {
    renderer = tfii_drawn_panel_renderer_create()
  }

  deinit {
    tfii_drawn_panel_renderer_destroy(renderer)
  }

  var heldBytes: Int {
    tfii_drawn_panel_renderer_held_bytes(renderer)
  }

  func release() {
    tfii_drawn_panel_renderer_release(renderer)
  }

  /// The frame's size in pixels, or why it has none.
  func frameSize(theme: TfiiDrawnPanelTheme, fonts: DrawnPanelFontFiles, scale: Double)
    -> Result<(width: Int, height: Int), DrawnPanelFailure>
  {
    var themeValues = theme
    var widthPixels: UInt32 = 0
    var heightPixels: UInt32 = 0
    let status = fonts.fonts.withUnsafeBufferPointer { fontList in
      tfii_drawn_panel_frame_size(
        &themeValues, fontList.baseAddress, fontList.count, scale, &widthPixels, &heightPixels)
    }
    guard status == TFII_DRAWN_PANEL_STATUS_OK else {
      return .failure(DrawnPanelFailure(status: status))
    }
    return .success((Int(widthPixels), Int(heightPixels)))
  }

  func render(
    theme: TfiiDrawnPanelTheme, fonts: DrawnPanelFontFiles, content: DrawnPanelContent,
    scale: Double
  ) -> Result<DrawnPanelFrame, DrawnPanelFailure> {
    let size: (width: Int, height: Int)
    switch frameSize(theme: theme, fonts: fonts, scale: scale) {
    case .success(let measured): size = measured
    case .failure(let failure): return .failure(failure)
    }
    let length = size.width * size.height * 4
    guard length > 0, let pixels = NSMutableData(length: length) else {
      return .failure(
        DrawnPanelFailure(status: TFII_DRAWN_PANEL_STATUS_DESTINATION_LENGTH_MISMATCH))
    }
    // Every text in one buffer, and every icon in another, so each pointer
    // the frame holds stays valid for the one call.
    var texts: [UInt8] = []
    func place(_ text: String) -> (offset: Int, length: Int) {
      let offset = texts.count
      texts.append(contentsOf: text.utf8)
      return (offset, texts.count - offset)
    }
    let query = place(content.query)
    let marked = place(content.markedText)
    let afterMarked = place(content.queryAfterMarked)
    let placeholder = place(content.placeholder)
    let count = place(content.resultCount)
    let rowTexts = content.rows.map { row in
      (title: place(row.title), detail: place(row.detail), neighbours: place(row.neighbours))
    }
    let noticeTexts = content.notices.map(place)
    var icons: [UInt8] = []
    let iconOffsets: [Int?] = content.rows.map { row in
      guard let iconPixels = row.iconPixels else { return nil }
      let offset = icons.count
      icons.append(contentsOf: iconPixels)
      return offset
    }
    var report = TfiiDrawnPanelReport()
    var themeValues = theme
    let status = texts.withUnsafeBufferPointer { textBuffer in
      icons.withUnsafeBufferPointer { iconBuffer in
        func text(_ placed: (offset: Int, length: Int)) -> TfiiDrawnPanelText {
          TfiiDrawnPanelText(
            utf8: placed.length == 0
              ? nil : textBuffer.baseAddress.map { base in base + placed.offset },
            length: placed.length)
        }
        let rows = zip(content.rows, zip(rowTexts, iconOffsets)).map { row, placed in
          let (texts, iconOffset) = placed
          let iconPointer = iconOffset.flatMap { offset in
            iconBuffer.baseAddress.map { base in base + offset }
          }
          return TfiiDrawnPanelRow(
            title: text(texts.title), detail: text(texts.detail),
            neighbours: text(texts.neighbours), unavailable: row.unavailable ? 1 : 0,
            icon_side_pixels: iconPointer == nil ? 0 : content.iconSidePixels,
            icon_bgra: iconPointer,
            icon_length: iconPointer == nil ? 0 : (row.iconPixels?.count ?? 0))
        }
        let notices = noticeTexts.map(text)
        return rows.withUnsafeBufferPointer { rowBuffer in
          notices.withUnsafeBufferPointer { noticeBuffer in
            fonts.fonts.withUnsafeBufferPointer { fontList in
              var frame = TfiiDrawnPanelFrame(
                query: text(query), marked_text: text(marked),
                query_after_marked: text(afterMarked), placeholder: text(placeholder),
                result_count: text(count), rows: rowBuffer.baseAddress, row_count: rowBuffer.count,
                has_selection: content.selectedRow == nil ? 0 : 1,
                selected_row: content.selectedRow ?? 0,
                scroll_anchor_row: content.scrollAnchorRow,
                notices: noticeBuffer.baseAddress, notice_count: noticeBuffer.count, scale: scale)
              return tfii_drawn_panel_render(
                renderer, &themeValues, fontList.baseAddress, fontList.count, &frame,
                pixels.mutableBytes.assumingMemoryBound(to: UInt8.self), length, &report)
            }
          }
        }
      }
    }
    guard status == TFII_DRAWN_PANEL_STATUS_OK else {
      return .failure(DrawnPanelFailure(status: status))
    }
    let bitmapInfo = CGBitmapInfo(
      rawValue: CGBitmapInfo.byteOrder32Little.rawValue
        | CGImageAlphaInfo.premultipliedFirst.rawValue)
    guard let provider = CGDataProvider(data: pixels),
      let colourSpace = CGColorSpace(name: CGColorSpace.sRGB),
      let image = CGImage(
        width: size.width, height: size.height, bitsPerComponent: 8, bitsPerPixel: 32,
        bytesPerRow: size.width * 4, space: colourSpace, bitmapInfo: bitmapInfo,
        provider: provider, decode: nil, shouldInterpolate: false, intent: .defaultIntent)
    else {
      return .failure(
        DrawnPanelFailure(
          status: TFII_DRAWN_PANEL_STATUS_OK,
          explanation: "The drawn panel's frame could not be made into an image"))
    }
    return .success(DrawnPanelFrame(image: image, report: report, pixelBytes: length))
  }
}

extension TfiiDrawnPanelTheme {
  /// The style sheet's values, each colour resolved in the appearance, as
  /// the native panel draws them.
  @MainActor
  init(styleSheet: PanelStyleSheet, appearance: NSAppearance) {
    var packed: [UInt32] = []
    appearance.performAsCurrentDrawingAppearance {
      packed = [
        styleSheet.panelFill, styleSheet.primaryText, styleSheet.secondaryText,
        styleSheet.dimText, styleSheet.divider, styleSheet.selectionFill,
        styleSheet.selectionText, styleSheet.outline, styleSheet.glow,
      ].map(Self.packedRGB)
    }
    let layout = styleSheet.layout
    self.init(
      corner_radius: styleSheet.cornerRadius,
      detail_font_size: Double(styleSheet.detailFont.pointSize),
      divider_to_list: layout.dividerToList, divider_width: layout.dividerWidth,
      glow_radius: styleSheet.glowRadius, glow_strength: styleSheet.glowOpacity,
      icon_size: layout.iconSize, icon_to_text: layout.iconToText,
      outline_width: styleSheet.outlineWidth,
      padding_horizontal: layout.paddingHorizontal, padding_vertical: layout.paddingVertical,
      panel_width: layout.panelWidth,
      query_font_size: Double(styleSheet.queryFont.pointSize),
      query_to_divider: layout.queryToDivider, row_pitch: layout.rowPitch,
      selection_corner_radius: layout.selectionCornerRadius,
      selection_inset: layout.selectionInset,
      title_font_size: Double(styleSheet.titleFont.pointSize),
      title_to_context_baseline: layout.titleToContextBaseline,
      glow_passes: UInt32(clamping: styleSheet.glowPasses),
      visible_rows: UInt32(clamping: layout.visibleRows),
      panel_fill_rgb: packed[0], primary_text_rgb: packed[1], secondary_text_rgb: packed[2],
      dim_text_rgb: packed[3], divider_colour_rgb: packed[4], selection_fill_rgb: packed[5],
      selection_text_rgb: packed[6], outline_colour_rgb: packed[7], glow_colour_rgb: packed[8])
  }

  /// A colour as `0xRRGGBB` in sRGB, opaque: every theme colour is.
  private static func packedRGB(_ colour: NSColor) -> UInt32 {
    let srgb = colour.usingColorSpace(.sRGB) ?? .black
    func channel(_ value: CGFloat) -> UInt32 { UInt32((min(max(value, 0), 1) * 255).rounded()) }
    return channel(srgb.redComponent) << 16 | channel(srgb.greenComponent) << 8
      | channel(srgb.blueComponent)
  }
}
