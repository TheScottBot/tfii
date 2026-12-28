//! The drawn panel's C ABI (section 13, WD21): the frame as plain C
//! structures, drawn by the safe `tfii-drawn-panel` API.
//! `include/tfii_drawn_panel.h` declares the same functions, structures and
//! values for the apps, and a test keeps the two equal.
//!
//! Every function checks its arguments and returns a status. Every count
//! and length is checked against its bound before the memory it describes
//! is read, so a caller's mistake is refused rather than read past; on any
//! status but success the report is not written, and neither is the
//! destination, except after `TFII_DRAWN_PANEL_STATUS_INTERNAL_FAILURE`,
//! when it may hold part of a frame. Drawing into a scratch frame and
//! copying it on success would cost a frame's copy every frame, up to the
//! frame bound, so the exception is stated instead.
//! A panic never crosses the ABI, where it would abort the app: each call
//! catches one and returns its own status, or null, or 0.

use std::io::Write;
use std::sync::Arc;

use tfii_drawn_panel::{
    DrawnPanelError, FontBytes, FontSource, FrameReport, MAXIMUM_DETAIL_BYTES,
    MAXIMUM_FALLBACK_FONTS, MAXIMUM_MARKED_TEXT_BYTES, MAXIMUM_NOTICE_BYTES, MAXIMUM_NOTICES,
    MAXIMUM_PLACEHOLDER_BYTES, MAXIMUM_QUERY_BYTES, MAXIMUM_RESULT_COUNT_BYTES, MAXIMUM_ROWS,
    MAXIMUM_TITLE_BYTES, PanelColour, PanelFonts, PanelFrame, PanelRenderer, PanelRow, PanelTheme,
    PixelRect, RowIcon, face_index_for_postscript_name,
};

/// The frame was drawn, or the value found.
pub const TFII_DRAWN_PANEL_STATUS_OK: i32 = 0;
/// A pointer that must not be null was, or a pointer with a nonzero length.
pub const TFII_DRAWN_PANEL_STATUS_NULL_ARGUMENT: i32 = 1;
/// A numeric theme token lay outside its bound, or was not a number.
pub const TFII_DRAWN_PANEL_STATUS_THEME_TOKEN_OUT_OF_RANGE: i32 = 2;
/// A colour had bits set above its 24 bits of red, green and blue.
pub const TFII_DRAWN_PANEL_STATUS_COLOUR_OUT_OF_RANGE: i32 = 3;
/// The scale lay outside 1 to 3, or was not a number.
pub const TFII_DRAWN_PANEL_STATUS_SCALE_OUT_OF_RANGE: i32 = 4;
/// A text was longer than its bound.
pub const TFII_DRAWN_PANEL_STATUS_TEXT_TOO_LONG: i32 = 5;
/// More rows than the bound.
pub const TFII_DRAWN_PANEL_STATUS_TOO_MANY_ROWS: i32 = 6;
/// More notices than the bound.
pub const TFII_DRAWN_PANEL_STATUS_TOO_MANY_NOTICES: i32 = 7;
/// More fallback fonts than the bound.
pub const TFII_DRAWN_PANEL_STATUS_TOO_MANY_FALLBACK_FONTS: i32 = 8;
/// The selected row was not one of the rows.
pub const TFII_DRAWN_PANEL_STATUS_SELECTED_ROW_OUT_OF_RANGE: i32 = 9;
/// An icon was not the icon size at the scale, or not its length.
pub const TFII_DRAWN_PANEL_STATUS_ICON_SIZE_MISMATCH: i32 = 10;
/// The theme's font, the first font, could not be read as a font.
pub const TFII_DRAWN_PANEL_STATUS_PRIMARY_FONT_UNREADABLE: i32 = 11;
/// The destination's length was not exactly the frame's.
pub const TFII_DRAWN_PANEL_STATUS_DESTINATION_LENGTH_MISMATCH: i32 = 12;
/// A text was not UTF-8.
pub const TFII_DRAWN_PANEL_STATUS_TEXT_NOT_UTF8: i32 = 13;
/// No font was given: the first font is the theme's.
pub const TFII_DRAWN_PANEL_STATUS_NO_FONTS: i32 = 14;
/// No face of the font carries the PostScript name.
pub const TFII_DRAWN_PANEL_STATUS_FACE_NOT_FOUND: i32 = 15;
/// A fault inside the library was caught before it could cross the ABI;
/// a renderer drawing at the time let go of what it held, and the
/// destination may hold part of a frame, to be discarded.
pub const TFII_DRAWN_PANEL_STATUS_INTERNAL_FAILURE: i32 = 16;

/// A renderer, opaque to the caller: what it keeps between frames.
pub struct TfiiDrawnPanelRenderer {
    renderer: PanelRenderer,
}

/// UTF-8 text, not terminated; null only when the length is 0.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct TfiiDrawnPanelText {
    pub utf8: *const u8,
    pub length: usize,
}

/// A font file's bytes, usually mapped, and which face of a collection.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct TfiiDrawnPanelFont {
    pub bytes: *const u8,
    pub length: usize,
    pub face_index: u32,
}

/// The theme with every `system` value resolved, colours as `0xRRGGBB`:
/// the sizes in name order, then the counts, then the colours, so no field
/// needs padding.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct TfiiDrawnPanelTheme {
    pub corner_radius: f64,
    pub detail_font_size: f64,
    pub divider_to_list: f64,
    pub divider_width: f64,
    pub glow_radius: f64,
    pub glow_strength: f64,
    pub icon_size: f64,
    pub icon_to_text: f64,
    pub outline_width: f64,
    pub padding_horizontal: f64,
    pub padding_vertical: f64,
    pub panel_width: f64,
    pub query_font_size: f64,
    pub query_to_divider: f64,
    pub row_pitch: f64,
    pub selection_corner_radius: f64,
    pub selection_inset: f64,
    pub title_font_size: f64,
    pub title_to_context_baseline: f64,
    pub glow_passes: u32,
    pub visible_rows: u32,
    pub panel_fill_rgb: u32,
    pub primary_text_rgb: u32,
    pub secondary_text_rgb: u32,
    pub dim_text_rgb: u32,
    pub divider_colour_rgb: u32,
    pub selection_fill_rgb: u32,
    pub selection_text_rgb: u32,
    pub outline_colour_rgb: u32,
    pub glow_colour_rgb: u32,
}

/// One result. `neighbours` is the line under the detail line, empty for a
/// row of two lines, with the bound and checks of `detail`. `icon_bgra` is
/// null for no icon; otherwise it holds `icon_side_pixels` squared pixels,
/// premultiplied BGRA.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct TfiiDrawnPanelRow {
    pub title: TfiiDrawnPanelText,
    pub detail: TfiiDrawnPanelText,
    pub neighbours: TfiiDrawnPanelText,
    pub unavailable: u32,
    pub icon_side_pixels: u32,
    pub icon_bgra: *const u8,
    pub icon_length: usize,
}

/// What one frame shows. `selected_row` is read only when `has_selection`
/// is nonzero. `query_after_marked` is the typed text after the marked
/// text, when a word within the query is reconverted, and shares the
/// query's bound with `query`.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct TfiiDrawnPanelFrame {
    pub query: TfiiDrawnPanelText,
    pub marked_text: TfiiDrawnPanelText,
    pub query_after_marked: TfiiDrawnPanelText,
    pub placeholder: TfiiDrawnPanelText,
    pub result_count: TfiiDrawnPanelText,
    pub rows: *const TfiiDrawnPanelRow,
    pub row_count: usize,
    pub has_selection: u32,
    pub selected_row: usize,
    pub scroll_anchor_row: usize,
    pub notices: *const TfiiDrawnPanelText,
    pub notice_count: usize,
    pub scale: f64,
}

/// A rectangle in the frame's pixels, top left origin, y downwards.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TfiiDrawnPanelRect {
    pub left: f64,
    pub top: f64,
    pub width: f64,
    pub height: f64,
}

/// What a frame drew and where. From the top of `list` down stand the
/// notices, `notice_slots` times `three_line_row_height`, then
/// `visible_row_count` whole rows from `first_visible_row`, one under the
/// other with nothing between them, each `three_line_row_height` high when
/// its `neighbours` is not empty and `two_line_row_height` when it is. The
/// heights are in pixels, unrounded.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TfiiDrawnPanelReport {
    pub width_pixels: u32,
    pub height_pixels: u32,
    pub panel: TfiiDrawnPanelRect,
    pub query_field: TfiiDrawnPanelRect,
    pub caret: TfiiDrawnPanelRect,
    pub result_count: TfiiDrawnPanelRect,
    pub list: TfiiDrawnPanelRect,
    pub row_text_left: f64,
    pub two_line_row_height: f64,
    pub three_line_row_height: f64,
    pub notice_slots: u32,
    pub first_visible_row: usize,
    pub visible_row_count: usize,
    /// Characters no font could draw, each shown as an empty box.
    pub missing_glyphs: u32,
    /// Glyphs that should be seen and are not, found only as they were drawn.
    pub undrawable_glyphs: u32,
    /// Fallback fonts that could not be read as fonts, or could not shape
    /// text they have the characters of, and were skipped. A font that only
    /// cannot draw what it has is passed over and not counted.
    pub unreadable_fallback_fonts: u32,
    pub notices_cut: u32,
}

/// The largest PostScript name looked up: names are at most 63 bytes.
const MAXIMUM_POSTSCRIPT_NAME_BYTES: usize = 256;

/// The largest icon side read: four times the largest icon size at the
/// largest scale, far past any real icon.
const MAXIMUM_ICON_SIDE_PIXELS: usize = 1024;

fn status_for(refusal: &DrawnPanelError) -> i32 {
    match refusal {
        DrawnPanelError::ThemeTokenOutOfRange { .. } => {
            TFII_DRAWN_PANEL_STATUS_THEME_TOKEN_OUT_OF_RANGE
        }
        DrawnPanelError::ColourOutOfRange { .. } => TFII_DRAWN_PANEL_STATUS_COLOUR_OUT_OF_RANGE,
        DrawnPanelError::ScaleOutOfRange => TFII_DRAWN_PANEL_STATUS_SCALE_OUT_OF_RANGE,
        DrawnPanelError::TextTooLong { .. } => TFII_DRAWN_PANEL_STATUS_TEXT_TOO_LONG,
        DrawnPanelError::TooManyRows { .. } => TFII_DRAWN_PANEL_STATUS_TOO_MANY_ROWS,
        DrawnPanelError::TooManyNotices { .. } => TFII_DRAWN_PANEL_STATUS_TOO_MANY_NOTICES,
        DrawnPanelError::TooManyFallbackFonts { .. } => {
            TFII_DRAWN_PANEL_STATUS_TOO_MANY_FALLBACK_FONTS
        }
        DrawnPanelError::SelectedRowOutOfRange => TFII_DRAWN_PANEL_STATUS_SELECTED_ROW_OUT_OF_RANGE,
        DrawnPanelError::IconSizeMismatch { .. } => TFII_DRAWN_PANEL_STATUS_ICON_SIZE_MISMATCH,
        DrawnPanelError::PrimaryFontUnreadable => TFII_DRAWN_PANEL_STATUS_PRIMARY_FONT_UNREADABLE,
        DrawnPanelError::DestinationLengthMismatch { .. } => {
            TFII_DRAWN_PANEL_STATUS_DESTINATION_LENGTH_MISMATCH
        }
    }
}

/// A slice from a caller's pointer and count, once the count is within its
/// bound: an empty slice for a count of 0, whatever the pointer.
///
/// # Safety
///
/// A non-null `pointer` is valid for reads of `count` values for `'call`.
unsafe fn caller_slice<'call, Value>(
    pointer: *const Value,
    count: usize,
    maximum_count: usize,
    too_many: i32,
) -> Result<&'call [Value], i32> {
    if count > maximum_count {
        return Err(too_many);
    }
    if count == 0 {
        return Ok(&[]);
    }
    if pointer.is_null() {
        return Err(TFII_DRAWN_PANEL_STATUS_NULL_ARGUMENT);
    }
    // SAFETY: non-null and valid for `count` values (this function's
    // contract), and `count` is within a bound far below `isize::MAX`
    // bytes for every value type passed here.
    Ok(unsafe { std::slice::from_raw_parts(pointer, count) })
}

/// A caller's text as `str`, its length checked against its bound first.
///
/// # Safety
///
/// As for [`caller_slice`].
unsafe fn caller_text<'call>(
    written: TfiiDrawnPanelText,
    maximum_bytes: usize,
) -> Result<&'call str, i32> {
    // SAFETY: passed on from this function's contract.
    let bytes = unsafe {
        caller_slice(
            written.utf8,
            written.length,
            maximum_bytes,
            TFII_DRAWN_PANEL_STATUS_TEXT_TOO_LONG,
        )
    }?;
    std::str::from_utf8(bytes).map_err(|_| TFII_DRAWN_PANEL_STATUS_TEXT_NOT_UTF8)
}

/// A font's bytes in the caller's memory. They are given only for as long as
/// this is borrowed, never for as long as the slice claims to live.
struct CallerFontBytes(&'static [u8]);

impl AsRef<[u8]> for CallerFontBytes {
    fn as_ref(&self) -> &[u8] {
        self.0
    }
}

/// A font's bytes, lent to the renderer for one call. The renderer takes
/// fonts as shares of an owner that lives as long as any share does, and the
/// caller's memory lives only as long as the call; so the lender keeps a
/// share itself, and when dropped sees that it is the only one left.
struct LentFont {
    bytes: Arc<CallerFontBytes>,
    face_index: u32,
}

impl LentFont {
    fn new(bytes: &'static [u8], face_index: u32) -> Self {
        Self {
            bytes: Arc::new(CallerFontBytes(bytes)),
            face_index,
        }
    }

    fn source(&self) -> FontSource {
        let shared: FontBytes = self.bytes.clone();
        FontSource {
            bytes: shared,
            face_index: self.face_index,
        }
    }

    /// Whether no share but the lender's is left, and so nothing else can
    /// reach the bytes.
    fn is_returned(&mut self) -> bool {
        Arc::get_mut(&mut self.bytes).is_some()
    }

    /// Says so on `messages` and calls `end_process` if a share is left.
    fn end_unless_returned(&mut self, messages: &mut dyn Write, end_process: fn() -> !) {
        if !self.is_returned() {
            // `eprintln!` would panic when this cannot be written, and that
            // panic would be caught in place of the end of the process.
            let _ = writeln!(
                messages,
                "tfii-drawn-panel-ffi: a font was kept after the call that lent it"
            );
            end_process();
        }
    }
}

impl Drop for LentFont {
    /// Ends the process if a share is left, which would be a fault in the
    /// renderer: it could be read after the caller has freed the memory.
    fn drop(&mut self) {
        self.end_unless_returned(&mut std::io::stderr(), std::process::abort);
    }
}

/// Lends the caller's fonts, the first the theme's, to `draw`. Nothing of
/// them is copied.
///
/// # Safety
///
/// As for [`caller_slice`], for the list and each font's bytes. A font's
/// length has no bound, since fonts are mapped files of any size, but it
/// must be at most `isize::MAX`, which is refused otherwise.
unsafe fn with_caller_fonts(
    fonts: *const TfiiDrawnPanelFont,
    font_count: usize,
    draw: impl FnOnce(&PanelFonts) -> Result<(), i32>,
) -> Result<(), i32> {
    if fonts.is_null() {
        return Err(TFII_DRAWN_PANEL_STATUS_NULL_ARGUMENT);
    }
    if font_count == 0 {
        return Err(TFII_DRAWN_PANEL_STATUS_NO_FONTS);
    }
    // SAFETY: passed on from this function's contract.
    let listed = unsafe {
        caller_slice(
            fonts,
            font_count,
            MAXIMUM_FALLBACK_FONTS + 1,
            TFII_DRAWN_PANEL_STATUS_TOO_MANY_FALLBACK_FONTS,
        )
    }?;
    // Declared before everything that shares it, so dropped after, whether
    // `draw` returns or panics.
    let lent = listed
        .iter()
        .map(|font| {
            // SAFETY: passed on from this function's contract; the bound is
            // the largest length a slice may have. The bytes are not static:
            // `LentFont` sees that nothing can reach them once it is dropped,
            // which is before this function returns.
            let bytes: &'static [u8] = unsafe {
                caller_slice(
                    font.bytes,
                    font.length,
                    usize::try_from(isize::MAX).unwrap_or(0),
                    TFII_DRAWN_PANEL_STATUS_PRIMARY_FONT_UNREADABLE,
                )
            }?;
            Ok(LentFont::new(bytes, font.face_index))
        })
        .collect::<Result<Vec<_>, i32>>()?;
    let fallbacks: Vec<FontSource> = lent[1..].iter().map(LentFont::source).collect();
    draw(&PanelFonts {
        primary: lent[0].source(),
        fallbacks: &fallbacks,
    })
}

fn colour(packed: u32, token: &'static str) -> Result<PanelColour, i32> {
    PanelColour::from_packed_rgb(packed, token).map_err(|refusal| status_for(&refusal))
}

fn theme_from(theme: &TfiiDrawnPanelTheme) -> Result<PanelTheme, i32> {
    Ok(PanelTheme {
        panel_fill: colour(theme.panel_fill_rgb, "panel_fill")?,
        primary_text: colour(theme.primary_text_rgb, "primary_text")?,
        secondary_text: colour(theme.secondary_text_rgb, "secondary_text")?,
        dim_text: colour(theme.dim_text_rgb, "dim_text")?,
        divider_colour: colour(theme.divider_colour_rgb, "divider_colour")?,
        selection_fill: colour(theme.selection_fill_rgb, "selection_fill")?,
        selection_text: colour(theme.selection_text_rgb, "selection_text")?,
        outline_colour: colour(theme.outline_colour_rgb, "outline_colour")?,
        glow_colour: colour(theme.glow_colour_rgb, "glow_colour")?,
        outline_width: theme.outline_width,
        glow_passes: theme.glow_passes,
        glow_radius: theme.glow_radius,
        glow_strength: theme.glow_strength,
        corner_radius: theme.corner_radius,
        query_font_size: theme.query_font_size,
        title_font_size: theme.title_font_size,
        detail_font_size: theme.detail_font_size,
        divider_width: theme.divider_width,
        panel_width: theme.panel_width,
        padding_horizontal: theme.padding_horizontal,
        padding_vertical: theme.padding_vertical,
        query_to_divider: theme.query_to_divider,
        divider_to_list: theme.divider_to_list,
        row_pitch: theme.row_pitch,
        title_to_context_baseline: theme.title_to_context_baseline,
        icon_size: theme.icon_size,
        icon_to_text: theme.icon_to_text,
        selection_inset: theme.selection_inset,
        selection_corner_radius: theme.selection_corner_radius,
        visible_rows: theme.visible_rows,
    })
}

/// A caller's row, each text and the icon checked before it is read.
///
/// # Safety
///
/// As for [`caller_slice`], for each text and the icon.
unsafe fn row_from<'call>(row: &TfiiDrawnPanelRow) -> Result<PanelRow<'call>, i32> {
    // SAFETY: passed on from this function's contract.
    let title = unsafe { caller_text(row.title, MAXIMUM_TITLE_BYTES) }?;
    // SAFETY: as above.
    let detail = unsafe { caller_text(row.detail, MAXIMUM_DETAIL_BYTES) }?;
    // SAFETY: as above.
    let neighbours = unsafe { caller_text(row.neighbours, MAXIMUM_DETAIL_BYTES) }?;
    let icon = if row.icon_bgra.is_null() {
        None
    } else {
        let side = usize::try_from(row.icon_side_pixels).unwrap_or(usize::MAX);
        if side > MAXIMUM_ICON_SIDE_PIXELS || row.icon_length != side * side * 4 {
            return Err(TFII_DRAWN_PANEL_STATUS_ICON_SIZE_MISMATCH);
        }
        // SAFETY: as above; the length is the side squared times 4, the
        // side bounded just here.
        let pixels = unsafe {
            caller_slice(
                row.icon_bgra,
                row.icon_length,
                MAXIMUM_ICON_SIDE_PIXELS * MAXIMUM_ICON_SIDE_PIXELS * 4,
                TFII_DRAWN_PANEL_STATUS_ICON_SIZE_MISMATCH,
            )
        }?;
        Some(RowIcon {
            side_pixels: row.icon_side_pixels,
            premultiplied_bgra: pixels,
        })
    };
    Ok(PanelRow {
        title,
        detail,
        neighbours,
        unavailable: row.unavailable != 0,
        icon,
    })
}

/// Everything a frame borrows from the caller, read and checked.
struct CallerFrame<'call> {
    query: &'call str,
    marked_text: &'call str,
    query_after_marked: &'call str,
    placeholder: &'call str,
    result_count: &'call str,
    rows: Vec<PanelRow<'call>>,
    notices: Vec<&'call str>,
    selected_row: Option<usize>,
    scroll_anchor_row: usize,
    scale: f64,
}

impl CallerFrame<'_> {
    fn frame(&self) -> PanelFrame<'_> {
        PanelFrame {
            query: self.query,
            marked_text: self.marked_text,
            query_after_marked: self.query_after_marked,
            placeholder: self.placeholder,
            result_count: self.result_count,
            rows: &self.rows,
            selected_row: self.selected_row,
            scroll_anchor_row: self.scroll_anchor_row,
            notices: &self.notices,
            scale: self.scale,
        }
    }
}

/// # Safety
///
/// As for [`caller_slice`], for every text, row and notice.
unsafe fn frame_from<'call>(frame: &TfiiDrawnPanelFrame) -> Result<CallerFrame<'call>, i32> {
    // SAFETY: each call passes on this function's contract.
    unsafe {
        let rows = caller_slice(
            frame.rows,
            frame.row_count,
            MAXIMUM_ROWS,
            TFII_DRAWN_PANEL_STATUS_TOO_MANY_ROWS,
        )?
        .iter()
        .map(|row| row_from(row))
        .collect::<Result<Vec<_>, i32>>()?;
        let notices = caller_slice(
            frame.notices,
            frame.notice_count,
            MAXIMUM_NOTICES,
            TFII_DRAWN_PANEL_STATUS_TOO_MANY_NOTICES,
        )?
        .iter()
        .map(|notice| caller_text(*notice, MAXIMUM_NOTICE_BYTES))
        .collect::<Result<Vec<_>, i32>>()?;
        Ok(CallerFrame {
            query: caller_text(frame.query, MAXIMUM_QUERY_BYTES)?,
            marked_text: caller_text(frame.marked_text, MAXIMUM_MARKED_TEXT_BYTES)?,
            query_after_marked: caller_text(frame.query_after_marked, MAXIMUM_QUERY_BYTES)?,
            placeholder: caller_text(frame.placeholder, MAXIMUM_PLACEHOLDER_BYTES)?,
            result_count: caller_text(frame.result_count, MAXIMUM_RESULT_COUNT_BYTES)?,
            rows,
            notices,
            selected_row: (frame.has_selection != 0).then_some(frame.selected_row),
            scroll_anchor_row: frame.scroll_anchor_row,
            scale: frame.scale,
        })
    }
}

fn rect_from(rect: PixelRect) -> TfiiDrawnPanelRect {
    TfiiDrawnPanelRect {
        left: rect.left,
        top: rect.top,
        width: rect.width,
        height: rect.height,
    }
}

fn report_from(report: &FrameReport) -> TfiiDrawnPanelReport {
    TfiiDrawnPanelReport {
        width_pixels: report.size.width_pixels,
        height_pixels: report.size.height_pixels,
        panel: rect_from(report.panel),
        query_field: rect_from(report.query_field),
        caret: rect_from(report.caret),
        result_count: rect_from(report.result_count),
        list: rect_from(report.list),
        row_text_left: report.two_line_row.text_left,
        two_line_row_height: report.two_line_row.slot.height,
        three_line_row_height: report.three_line_row.slot.height,
        notice_slots: report.notice_slots,
        first_visible_row: report.first_visible_row,
        visible_row_count: report.visible_row_count,
        missing_glyphs: report.missing_glyphs,
        undrawable_glyphs: report.undrawable_glyphs,
        unreadable_fallback_fonts: report.unreadable_fallback_fonts,
        notices_cut: u32::from(report.notices_cut),
    }
}

fn status_of(outcome: Result<(), i32>) -> i32 {
    outcome.map_or_else(|status| status, |()| TFII_DRAWN_PANEL_STATUS_OK)
}

/// Runs a call's body, returning a panic as a status rather than letting it
/// unwind into the caller's frames.
fn guarded_status(body: impl FnOnce() -> i32) -> i32 {
    crate::guarded(TFII_DRAWN_PANEL_STATUS_INTERNAL_FAILURE, body)
}

/// Makes a renderer, holding nothing until it draws; null if it could not.
#[unsafe(no_mangle)]
pub extern "C" fn tfii_drawn_panel_renderer_create() -> *mut TfiiDrawnPanelRenderer {
    std::panic::catch_unwind(|| {
        Box::into_raw(Box::new(TfiiDrawnPanelRenderer {
            renderer: PanelRenderer::new(),
        }))
    })
    .unwrap_or(std::ptr::null_mut())
}

/// Destroys a renderer and everything it holds. Null does nothing.
///
/// # Safety
///
/// `renderer` is null or came from `tfii_drawn_panel_renderer_create` and
/// was not destroyed, and is not used again.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tfii_drawn_panel_renderer_destroy(renderer: *mut TfiiDrawnPanelRenderer) {
    if !renderer.is_null() {
        // SAFETY: the pointer came from `Box::into_raw` in
        // `tfii_drawn_panel_renderer_create` and is destroyed once (this
        // function's contract).
        let owned = unsafe { Box::from_raw(renderer) };
        // Dropping frees memory only, but a panic still may not cross.
        drop(std::panic::catch_unwind(std::panic::AssertUnwindSafe(
            move || drop(owned),
        )));
    }
}

/// The bytes a renderer holds between frames; 0 for null.
///
/// # Safety
///
/// `renderer` is null or a live renderer not used elsewhere during the call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tfii_drawn_panel_renderer_held_bytes(
    renderer: *const TfiiDrawnPanelRenderer,
) -> usize {
    // SAFETY: null or live (this function's contract).
    let held = unsafe { renderer.as_ref() };
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        held.map_or(0, |held| held.renderer.held_bytes())
    }))
    .unwrap_or(0)
}

/// Gives back everything a renderer holds between frames, as when the panel
/// is dismissed. Null does nothing.
///
/// # Safety
///
/// As for [`tfii_drawn_panel_renderer_held_bytes`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tfii_drawn_panel_renderer_release(renderer: *mut TfiiDrawnPanelRenderer) {
    // SAFETY: null or live and unaliased (this function's contract).
    if let Some(held) = unsafe { renderer.as_mut() } {
        drop(std::panic::catch_unwind(std::panic::AssertUnwindSafe(
            || {
                held.renderer.release();
            },
        )));
    }
}

/// The size of every frame drawn with this theme, fonts and scale. The
/// sizes are written only on success.
///
/// # Safety
///
/// Each pointer is null, which is refused, or valid for its type, `fonts`
/// for `font_count` fonts each valid for its length.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tfii_drawn_panel_frame_size(
    theme: *const TfiiDrawnPanelTheme,
    fonts: *const TfiiDrawnPanelFont,
    font_count: usize,
    scale: f64,
    width_pixels: *mut u32,
    height_pixels: *mut u32,
) -> i32 {
    guarded_status(|| {
        // SAFETY: each pointer is null, refused here, or valid (this function's
        // contract).
        let outcome = unsafe {
            let (Some(theme), Some(width_pixels), Some(height_pixels)) = (
                theme.as_ref(),
                width_pixels.as_mut(),
                height_pixels.as_mut(),
            ) else {
                return TFII_DRAWN_PANEL_STATUS_NULL_ARGUMENT;
            };
            with_caller_fonts(fonts, font_count, |panel_fonts| {
                let theme = theme_from(theme)?;
                let size = PanelRenderer::frame_size(&theme, panel_fonts, scale)
                    .map_err(|refusal| status_for(&refusal))?;
                *width_pixels = size.width_pixels;
                *height_pixels = size.height_pixels;
                Ok(())
            })
        };
        status_of(outcome)
    })
}

/// Draws a frame into `destination`, exactly the frame's length: top row
/// first, four bytes a pixel, blue, green, red and alpha, premultiplied.
/// Writes the report on success only.
///
/// # Safety
///
/// Each pointer is null, which is refused, or valid for its type and length
/// and not used by anything else during the call; every text, row, notice
/// and font it points to likewise.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tfii_drawn_panel_render(
    renderer: *mut TfiiDrawnPanelRenderer,
    theme: *const TfiiDrawnPanelTheme,
    fonts: *const TfiiDrawnPanelFont,
    font_count: usize,
    frame: *const TfiiDrawnPanelFrame,
    destination: *mut u8,
    destination_length: usize,
    report: *mut TfiiDrawnPanelReport,
) -> i32 {
    let draw = || {
        // SAFETY: each pointer is null, refused here, or valid and unaliased
        // (this function's contract). The destination's length is refused past
        // `isize::MAX`, and checked by the renderer to be exactly the frame's
        // before anything is written.
        let outcome = unsafe {
            let (Some(held), Some(theme), Some(frame), Some(report), false) = (
                renderer.as_mut(),
                theme.as_ref(),
                frame.as_ref(),
                report.as_mut(),
                destination.is_null(),
            ) else {
                return TFII_DRAWN_PANEL_STATUS_NULL_ARGUMENT;
            };
            if isize::try_from(destination_length).is_err() {
                return TFII_DRAWN_PANEL_STATUS_DESTINATION_LENGTH_MISMATCH;
            }
            with_caller_fonts(fonts, font_count, |panel_fonts| {
                let theme = theme_from(theme)?;
                let caller_frame = frame_from(frame)?;
                let frame = caller_frame.frame();
                let size = PanelRenderer::frame_size(&theme, panel_fonts, frame.scale)
                    .map_err(|refusal| status_for(&refusal))?;
                if destination_length != size.buffer_length() {
                    return Err(TFII_DRAWN_PANEL_STATUS_DESTINATION_LENGTH_MISMATCH);
                }
                let buffer = std::slice::from_raw_parts_mut(destination, destination_length);
                draw_and_report(
                    &mut held.renderer,
                    &theme,
                    panel_fonts,
                    &frame,
                    buffer,
                    report,
                )
            })
        };
        status_of(outcome)
    };
    // SAFETY: the renderer is null or live (this function's contract), and a
    // call that panicked no longer uses it.
    unsafe { guarded_drawing(renderer, draw) }
}

/// Draws a frame, and writes its report once it is drawn whole.
fn draw_and_report(
    renderer: &mut PanelRenderer,
    theme: &PanelTheme,
    fonts: &PanelFonts,
    frame: &PanelFrame,
    destination: &mut [u8],
    report: &mut TfiiDrawnPanelReport,
) -> Result<(), i32> {
    let drawn = renderer
        .render_into(theme, fonts, frame, destination)
        .map_err(|refusal| status_for(&refusal))?;
    *report = report_from(&drawn);
    Ok(())
}

/// Runs `draw`, and returns a panic as its status once the renderer, which
/// may have been left part way through, has let go of what it held.
///
/// # Safety
///
/// `renderer` is null or live, and nothing uses it once `draw` has ended.
unsafe fn guarded_drawing(
    renderer: *mut TfiiDrawnPanelRenderer,
    draw: impl FnOnce() -> i32,
) -> i32 {
    let status = guarded_status(draw);
    if status == TFII_DRAWN_PANEL_STATUS_INTERNAL_FAILURE {
        // SAFETY: passed on from this function's contract.
        unsafe { tfii_drawn_panel_renderer_release(renderer) };
    }
    status
}

/// Which face of a font file carries a PostScript name, as CoreText names a
/// fallback font. A file of one face is that face. Writes the index on
/// success only.
///
/// # Safety
///
/// Each pointer is null, which is refused, or valid for its length.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tfii_drawn_panel_face_index(
    font_bytes: *const u8,
    font_length: usize,
    postscript_name: *const u8,
    name_length: usize,
    face_index: *mut u32,
) -> i32 {
    guarded_status(|| {
        // SAFETY: each pointer is null, refused here, or valid for its length
        // (this function's contract).
        let outcome = unsafe {
            let (false, false, Some(face_index)) = (
                font_bytes.is_null(),
                postscript_name.is_null(),
                face_index.as_mut(),
            ) else {
                return TFII_DRAWN_PANEL_STATUS_NULL_ARGUMENT;
            };
            let name = caller_text(
                TfiiDrawnPanelText {
                    utf8: postscript_name,
                    length: name_length,
                },
                MAXIMUM_POSTSCRIPT_NAME_BYTES,
            );
            name.and_then(|name| {
                // As in `with_caller_fonts`, the bytes are not static, and
                // `lent` sees that nothing can reach them once it is dropped.
                let bytes: &'static [u8] = caller_slice(
                    font_bytes,
                    font_length,
                    usize::try_from(isize::MAX).unwrap_or(0),
                    TFII_DRAWN_PANEL_STATUS_FACE_NOT_FOUND,
                )?;
                let lent = LentFont::new(bytes, 0);
                *face_index = face_index_for_postscript_name(&lent.source().bytes, name)
                    .ok_or(TFII_DRAWN_PANEL_STATUS_FACE_NOT_FOUND)?;
                Ok(())
            })
        };
        status_of(outcome)
    })
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use tfii_drawn_panel::NUMERIC_TOKEN_BOUNDS;

    use super::*;

    /// A panic inside the library never crosses the ABI: it is caught and
    /// returned as a status of its own.
    #[test]
    fn a_panic_within_a_call_is_returned_as_a_status() {
        assert_eq!(
            guarded_status(|| TFII_DRAWN_PANEL_STATUS_OK),
            TFII_DRAWN_PANEL_STATUS_OK
        );
        assert_eq!(
            guarded_status(|| panic!("a fault planted by the test")),
            TFII_DRAWN_PANEL_STATUS_INTERNAL_FAILURE
        );
    }

    /// Owns a font's bytes, and panics in place of giving them once they
    /// have been asked for as often as it allows. No font file is known to
    /// make the renderer panic, so this stands for whatever would.
    struct FontThatPanics {
        bytes: Vec<u8>,
        reads_allowed: AtomicUsize,
    }

    impl AsRef<[u8]> for FontThatPanics {
        fn as_ref(&self) -> &[u8] {
            self.reads_allowed
                .try_update(Ordering::Relaxed, Ordering::Relaxed, |reads| {
                    reads.checked_sub(1)
                })
                .expect("a fault planted by the test");
            &self.bytes
        }
    }

    fn theme_font() -> Vec<u8> {
        let font_file = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../third_party/jetbrainsmono/JetBrainsMono-Regular.ttf"
        );
        std::fs::read(font_file).expect("the vendored theme font is readable")
    }

    /// A theme with each size at its minimum, so the frame is small.
    fn smallest_theme() -> PanelTheme {
        let minimum = |token: &str| {
            NUMERIC_TOKEN_BOUNDS
                .iter()
                .find(|bound| bound.token == token)
                .expect("a numeric token")
                .minimum
        };
        let [dark, light] = [PanelColour::new(0, 0, 0), PanelColour::new(255, 255, 255)];
        PanelTheme {
            panel_fill: dark,
            primary_text: light,
            secondary_text: light,
            dim_text: light,
            divider_colour: light,
            selection_fill: light,
            selection_text: dark,
            outline_colour: light,
            glow_colour: light,
            outline_width: minimum("outline_width"),
            glow_passes: 1,
            glow_radius: minimum("glow_radius"),
            glow_strength: minimum("glow_strength"),
            corner_radius: minimum("corner_radius"),
            query_font_size: minimum("query_font_size"),
            title_font_size: minimum("title_font_size"),
            detail_font_size: minimum("detail_font_size"),
            divider_width: minimum("divider_width"),
            panel_width: minimum("panel_width"),
            padding_horizontal: minimum("padding_horizontal"),
            padding_vertical: minimum("padding_vertical"),
            query_to_divider: minimum("query_to_divider"),
            divider_to_list: minimum("divider_to_list"),
            row_pitch: minimum("row_pitch"),
            title_to_context_baseline: minimum("title_to_context_baseline"),
            icon_size: minimum("icon_size"),
            icon_to_text: minimum("icon_to_text"),
            selection_inset: minimum("selection_inset"),
            selection_corner_radius: minimum("selection_corner_radius"),
            visible_rows: 1,
        }
    }

    /// A panic inside the renderer comes back as its own status, with the
    /// report unwritten; the destination has been drawn into by then, as the
    /// header says it may, and the renderer holds nothing afterwards.
    #[test]
    fn a_panic_while_drawing_returns_its_status_and_writes_no_report() {
        const UNTOUCHED: u8 = 0xa5;
        let renderer = tfii_drawn_panel_renderer_create();
        let theme = smallest_theme();
        // The renderer asks for a fallback font's bytes at the start of a
        // frame, and then when it meets a character the theme's font lacks.
        let panicking = FontThatPanics {
            bytes: theme_font(),
            reads_allowed: AtomicUsize::new(1),
        };
        let fallbacks = [FontSource::new(panicking, 0)];
        let fonts = |fallbacks| PanelFonts {
            primary: FontSource::new(theme_font(), 0),
            fallbacks,
        };
        let frame = PanelFrame {
            query: "report \u{4f1a}",
            marked_text: "",
            query_after_marked: "",
            placeholder: "",
            result_count: "",
            rows: &[],
            selected_row: None,
            scroll_anchor_row: 0,
            notices: &[],
            scale: 1.0,
        };
        let length = PanelRenderer::frame_size(&theme, &fonts(&[]), 1.0)
            .expect("the smallest theme has a size")
            .buffer_length();
        let draw = |fallbacks| {
            let mut destination = vec![UNTOUCHED; length];
            let mut report = TfiiDrawnPanelReport::default();
            // SAFETY: the renderer is live, and only this call uses it.
            let status = unsafe {
                guarded_drawing(renderer, || {
                    status_of(draw_and_report(
                        &mut (*renderer).renderer,
                        &theme,
                        &fonts(fallbacks),
                        &frame,
                        &mut destination,
                        &mut report,
                    ))
                })
            };
            // SAFETY: the renderer is live.
            let held = unsafe { tfii_drawn_panel_renderer_held_bytes(renderer) };
            (status, report, destination, held)
        };
        let (status, report, _, held) = draw(&[]);
        assert_eq!(status, TFII_DRAWN_PANEL_STATUS_OK);
        assert_ne!(report, TfiiDrawnPanelReport::default());
        assert!(held > 0);
        let (status, report, destination, held) = draw(&fallbacks);
        assert_eq!(status, TFII_DRAWN_PANEL_STATUS_INTERNAL_FAILURE);
        assert_eq!(report, TfiiDrawnPanelReport::default());
        assert!(destination.iter().any(|byte| *byte != UNTOUCHED));
        assert_eq!(held, 0);
        // SAFETY: the renderer is live, and is not used again.
        unsafe { tfii_drawn_panel_renderer_destroy(renderer) };
    }

    #[test]
    fn a_lent_font_is_returned_only_once_no_share_of_it_is_left() {
        let mut lent = LentFont::new(b"a font", 0);
        assert!(lent.is_returned());
        let kept = lent.source();
        assert!(!lent.is_returned());
        let kept_again = kept.clone();
        drop(kept);
        assert!(!lent.is_returned());
        let weak = Arc::downgrade(&kept_again.bytes);
        drop(kept_again);
        assert!(!lent.is_returned());
        drop(weak);
        assert!(lent.is_returned());
    }

    /// A standard error whose reader has gone.
    struct NobodyReads;

    impl Write for NobodyReads {
        fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
            Err(std::io::ErrorKind::BrokenPipe.into())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Err(std::io::ErrorKind::BrokenPipe.into())
        }
    }

    /// The caller may free the memory once the call returns, so the process
    /// ends there and then, though nobody reads what it says of it: a
    /// failure to write that would otherwise be a panic, and be caught.
    /// The end is stood in for by a panic of its own, since a process that
    /// really aborts leaves a crash report on the Mac at each run.
    #[test]
    fn a_font_kept_after_its_call_ends_the_process() {
        const ENDED: &str = "the process would end here";
        let ends = |lent: &mut LentFont, messages: &mut dyn Write| {
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                lent.end_unless_returned(messages, || std::panic::panic_any(ENDED));
            }))
            .is_err_and(|ended| ended.downcast_ref() == Some(&ENDED))
        };
        let mut lent = LentFont::new(b"a font", 0);
        let mut said = Vec::new();
        assert!(!ends(&mut lent, &mut said));
        assert_eq!(String::from_utf8_lossy(&said), "");
        let kept = lent.source();
        assert!(ends(&mut lent, &mut said));
        assert!(String::from_utf8_lossy(&said).contains("a font was kept"));
        assert!(ends(&mut lent, &mut NobodyReads));
        drop(kept);
        assert!(!ends(&mut lent, &mut said));
    }
}
