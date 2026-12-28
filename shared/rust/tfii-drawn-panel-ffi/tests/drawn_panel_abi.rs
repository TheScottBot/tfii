//! The drawn panel's C ABI (WE14), called from Rust as the panel apps call
//! it: a frame drawn through it is the frame the Rust API draws, every
//! refusal returns its own status before anything is read past a bound or
//! written, the renderer gives back what it holds, and
//! `include/tfii_drawn_panel.h` agrees with `src/drawn_panel.rs` in every
//! value, structure and declaration.
// Calling the ABI is calling `unsafe extern "C"` functions; this crate is on
// the unsafe allowlist (section 3).
#![allow(unsafe_code)]

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::ptr;

#[path = "support/abi_theme.rs"]
mod abi_theme;

use abi_theme::abi_theme;
use tfii_drawn_panel::{
    FontSource, MAXIMUM_DETAIL_BYTES, MAXIMUM_FALLBACK_FONTS, MAXIMUM_NOTICES, MAXIMUM_QUERY_BYTES,
    MAXIMUM_ROWS, PanelColour, PanelFonts, PanelFrame, PanelRenderer, PanelRow, PanelTheme,
    RowIcon,
};
use tfii_drawn_panel_ffi::{
    TFII_DRAWN_PANEL_STATUS_COLOUR_OUT_OF_RANGE,
    TFII_DRAWN_PANEL_STATUS_DESTINATION_LENGTH_MISMATCH, TFII_DRAWN_PANEL_STATUS_FACE_NOT_FOUND,
    TFII_DRAWN_PANEL_STATUS_ICON_SIZE_MISMATCH, TFII_DRAWN_PANEL_STATUS_NO_FONTS,
    TFII_DRAWN_PANEL_STATUS_NULL_ARGUMENT, TFII_DRAWN_PANEL_STATUS_OK,
    TFII_DRAWN_PANEL_STATUS_PRIMARY_FONT_UNREADABLE, TFII_DRAWN_PANEL_STATUS_SCALE_OUT_OF_RANGE,
    TFII_DRAWN_PANEL_STATUS_SELECTED_ROW_OUT_OF_RANGE, TFII_DRAWN_PANEL_STATUS_TEXT_NOT_UTF8,
    TFII_DRAWN_PANEL_STATUS_TEXT_TOO_LONG, TFII_DRAWN_PANEL_STATUS_THEME_TOKEN_OUT_OF_RANGE,
    TFII_DRAWN_PANEL_STATUS_TOO_MANY_FALLBACK_FONTS, TFII_DRAWN_PANEL_STATUS_TOO_MANY_NOTICES,
    TFII_DRAWN_PANEL_STATUS_TOO_MANY_ROWS, TfiiDrawnPanelFont, TfiiDrawnPanelFrame,
    TfiiDrawnPanelRect, TfiiDrawnPanelRenderer, TfiiDrawnPanelReport, TfiiDrawnPanelRow,
    TfiiDrawnPanelText, TfiiDrawnPanelTheme, tfii_drawn_panel_face_index,
    tfii_drawn_panel_frame_size, tfii_drawn_panel_render, tfii_drawn_panel_renderer_create,
    tfii_drawn_panel_renderer_destroy, tfii_drawn_panel_renderer_held_bytes,
    tfii_drawn_panel_renderer_release,
};

/// What the caller's buffer starts as, so a test can see it was not written.
const UNTOUCHED: u8 = 0xa5;

fn crate_file(relative_path: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(relative_path)
}

fn theme_font() -> Vec<u8> {
    std::fs::read(crate_file(
        "../../../third_party/jetbrainsmono/JetBrainsMono-Regular.ttf",
    ))
    .expect("the vendored theme font is readable")
}

/// The fixture, its fonts and rows through the ABI, and the theme: what
/// every refusal test starts from.
fn prepared() -> (
    Fixture,
    [TfiiDrawnPanelFont; 1],
    Vec<TfiiDrawnPanelRow>,
    TfiiDrawnPanelTheme,
) {
    let fixture = Fixture::new();
    let fonts = fixture.abi_fonts();
    let rows = fixture.abi_rows();
    (fixture, fonts, rows, abi_theme())
}

fn colour(packed: u32) -> PanelColour {
    PanelColour::from_packed_rgb(packed, "test colour").expect("24 bits")
}

/// The same theme as the Rust API takes it.
fn rust_theme() -> PanelTheme {
    let abi = abi_theme();
    PanelTheme {
        panel_fill: colour(abi.panel_fill_rgb),
        primary_text: colour(abi.primary_text_rgb),
        secondary_text: colour(abi.secondary_text_rgb),
        dim_text: colour(abi.dim_text_rgb),
        divider_colour: colour(abi.divider_colour_rgb),
        selection_fill: colour(abi.selection_fill_rgb),
        selection_text: colour(abi.selection_text_rgb),
        outline_colour: colour(abi.outline_colour_rgb),
        glow_colour: colour(abi.glow_colour_rgb),
        outline_width: abi.outline_width,
        glow_passes: abi.glow_passes,
        glow_radius: abi.glow_radius,
        glow_strength: abi.glow_strength,
        corner_radius: abi.corner_radius,
        query_font_size: abi.query_font_size,
        title_font_size: abi.title_font_size,
        detail_font_size: abi.detail_font_size,
        divider_width: abi.divider_width,
        panel_width: abi.panel_width,
        padding_horizontal: abi.padding_horizontal,
        padding_vertical: abi.padding_vertical,
        query_to_divider: abi.query_to_divider,
        divider_to_list: abi.divider_to_list,
        row_pitch: abi.row_pitch,
        title_to_context_baseline: abi.title_to_context_baseline,
        icon_size: abi.icon_size,
        icon_to_text: abi.icon_to_text,
        selection_inset: abi.selection_inset,
        selection_corner_radius: abi.selection_corner_radius,
        visible_rows: abi.visible_rows,
    }
}

fn text(written: &str) -> TfiiDrawnPanelText {
    TfiiDrawnPanelText {
        utf8: written.as_ptr(),
        length: written.len(),
    }
}

fn bytes_as_text(bytes: &[u8]) -> TfiiDrawnPanelText {
    TfiiDrawnPanelText {
        utf8: bytes.as_ptr(),
        length: bytes.len(),
    }
}

const TITLES: [&str; 3] = [
    "Quarterly report.pdf",
    "Квартальный отчёт",
    "report-draft.md",
];
const DETAIL: &str = "Window, Preview";
/// The second row's neighbours; the others have none, a null text.
const NEIGHBOURS: &str = "← Drafts · → Sent";
const NOTICE: &str = "The window could not be focused";
/// The theme's icon size, 12, at the fixture's scale of 2.
const ICON_SIDE: u32 = 24;

fn icon_pixels() -> Vec<u8> {
    vec![0x80; 24 * 24 * 4]
}

/// One frame, as owned values both APIs can borrow.
struct Fixture {
    font: Vec<u8>,
    icon: Vec<u8>,
}

impl Fixture {
    fn new() -> Self {
        Self {
            font: theme_font(),
            icon: icon_pixels(),
        }
    }

    fn abi_fonts(&self) -> [TfiiDrawnPanelFont; 1] {
        [TfiiDrawnPanelFont {
            bytes: self.font.as_ptr(),
            length: self.font.len(),
            face_index: 0,
        }]
    }

    fn abi_rows(&self) -> Vec<TfiiDrawnPanelRow> {
        TITLES
            .iter()
            .enumerate()
            .map(|(row_index, title)| TfiiDrawnPanelRow {
                title: text(title),
                detail: text(DETAIL),
                neighbours: if row_index == 1 {
                    text(NEIGHBOURS)
                } else {
                    TfiiDrawnPanelText {
                        utf8: ptr::null(),
                        length: 0,
                    }
                },
                unavailable: u32::from(row_index == 2),
                icon_side_pixels: if row_index == 1 { 0 } else { ICON_SIDE },
                icon_bgra: if row_index == 1 {
                    ptr::null()
                } else {
                    self.icon.as_ptr()
                },
                icon_length: if row_index == 1 { 0 } else { self.icon.len() },
            })
            .collect()
    }

    fn abi_frame(
        rows: &[TfiiDrawnPanelRow],
        notices: &[TfiiDrawnPanelText],
    ) -> TfiiDrawnPanelFrame {
        TfiiDrawnPanelFrame {
            query: text("report"),
            marked_text: text(""),
            query_after_marked: text(""),
            placeholder: text("Search windows and tabs"),
            result_count: text("3 results"),
            rows: rows.as_ptr(),
            row_count: rows.len(),
            has_selection: 1,
            selected_row: 1,
            scroll_anchor_row: 0,
            notices: notices.as_ptr(),
            notice_count: notices.len(),
            scale: 2.0,
        }
    }

    fn rust_render(&self) -> tfii_drawn_panel::RenderedFrame {
        let rows: Vec<PanelRow> = TITLES
            .iter()
            .enumerate()
            .map(|(row_index, title)| PanelRow {
                title,
                detail: DETAIL,
                neighbours: if row_index == 1 { NEIGHBOURS } else { "" },
                unavailable: row_index == 2,
                icon: (row_index != 1).then_some(RowIcon {
                    side_pixels: ICON_SIDE,
                    premultiplied_bgra: &self.icon,
                }),
            })
            .collect();
        let fonts = PanelFonts {
            primary: FontSource::new(self.font.clone(), 0),
            fallbacks: &[],
        };
        let frame = PanelFrame {
            query: "report",
            marked_text: "",
            query_after_marked: "",
            placeholder: "Search windows and tabs",
            result_count: "3 results",
            rows: &rows,
            selected_row: Some(1),
            scroll_anchor_row: 0,
            notices: &[NOTICE],
            scale: 2.0,
        };
        PanelRenderer::new()
            .render(&rust_theme(), &fonts, &frame)
            .expect("the fixture draws")
    }
}

/// A renderer made through the ABI and destroyed when dropped.
struct AbiRenderer(*mut TfiiDrawnPanelRenderer);

impl AbiRenderer {
    fn new() -> Self {
        let renderer = tfii_drawn_panel_renderer_create();
        assert!(!renderer.is_null());
        Self(renderer)
    }
}

impl Drop for AbiRenderer {
    fn drop(&mut self) {
        // SAFETY: the pointer came from `tfii_drawn_panel_renderer_create`
        // and is destroyed once, here.
        unsafe { tfii_drawn_panel_renderer_destroy(self.0) };
    }
}

fn frame_size(
    theme: &TfiiDrawnPanelTheme,
    fonts: &[TfiiDrawnPanelFont],
    scale: f64,
) -> (i32, u32, u32) {
    let mut width_pixels = 0;
    let mut height_pixels = 0;
    // SAFETY: every pointer describes a live value for the whole call.
    let status = unsafe {
        tfii_drawn_panel_frame_size(
            theme,
            fonts.as_ptr(),
            fonts.len(),
            scale,
            &raw mut width_pixels,
            &raw mut height_pixels,
        )
    };
    (status, width_pixels, height_pixels)
}

fn render(
    renderer: &AbiRenderer,
    theme: &TfiiDrawnPanelTheme,
    fonts: &[TfiiDrawnPanelFont],
    frame: &TfiiDrawnPanelFrame,
    destination: &mut [u8],
) -> (i32, TfiiDrawnPanelReport) {
    let mut report = TfiiDrawnPanelReport::default();
    // SAFETY: every pointer describes a live value for the whole call.
    let status = unsafe {
        tfii_drawn_panel_render(
            renderer.0,
            theme,
            fonts.as_ptr(),
            fonts.len(),
            frame,
            destination.as_mut_ptr(),
            destination.len(),
            &raw mut report,
        )
    };
    (status, report)
}

fn the_frames_length(fixture: &Fixture) -> usize {
    let (status, width_pixels, height_pixels) = frame_size(&abi_theme(), &fixture.abi_fonts(), 2.0);
    assert_eq!(status, TFII_DRAWN_PANEL_STATUS_OK);
    usize::try_from(width_pixels * height_pixels * 4).expect("a small frame")
}

fn rect_of(rect: tfii_drawn_panel::PixelRect) -> TfiiDrawnPanelRect {
    TfiiDrawnPanelRect {
        left: rect.left,
        top: rect.top,
        width: rect.width,
        height: rect.height,
    }
}

#[test]
fn a_frame_drawn_through_the_abi_is_the_frame_the_rust_api_draws_with_its_report() {
    let fixture = Fixture::new();
    let rows = fixture.abi_rows();
    let notices = [text(NOTICE)];
    let frame = Fixture::abi_frame(&rows, &notices);
    let renderer = AbiRenderer::new();
    let mut destination = vec![UNTOUCHED; the_frames_length(&fixture)];
    let (status, report) = render(
        &renderer,
        &abi_theme(),
        &fixture.abi_fonts(),
        &frame,
        &mut destination,
    );
    assert_eq!(status, TFII_DRAWN_PANEL_STATUS_OK);
    let expected = fixture.rust_render();
    assert!(destination == expected.pixels, "the ABI drew another frame");
    let expected_report = expected.report;
    assert_eq!(report.width_pixels, expected_report.size.width_pixels);
    assert_eq!(report.height_pixels, expected_report.size.height_pixels);
    assert_eq!(report.panel, rect_of(expected_report.panel));
    assert_eq!(report.query_field, rect_of(expected_report.query_field));
    assert_eq!(report.caret, rect_of(expected_report.caret));
    assert_eq!(report.result_count, rect_of(expected_report.result_count));
    assert_eq!(report.list, rect_of(expected_report.list));
    let two_line_row = expected_report.two_line_row;
    let three_line_row = expected_report.three_line_row;
    assert_eq!(report.row_text_left, two_line_row.text_left);
    assert_eq!(report.two_line_row_height, two_line_row.slot.height);
    assert_eq!(report.three_line_row_height, three_line_row.slot.height);
    assert!(report.three_line_row_height > report.two_line_row_height);
    assert_eq!(report.notice_slots, expected_report.notice_slots);
    assert_eq!(report.first_visible_row, expected_report.first_visible_row);
    assert_eq!(report.visible_row_count, expected_report.visible_row_count);
    assert_eq!(report.missing_glyphs, expected_report.missing_glyphs);
    assert_eq!(report.undrawable_glyphs, expected_report.undrawable_glyphs);
    assert_eq!(
        report.unreadable_fallback_fonts,
        expected_report.unreadable_fallback_fonts
    );
    assert_eq!(report.notices_cut, u32::from(expected_report.notices_cut));
    assert_eq!(report.visible_row_count, 3);
    assert_eq!(report.notice_slots, 1);
}

#[test]
fn the_renderer_holds_memory_only_until_it_is_released() {
    let fixture = Fixture::new();
    let rows = fixture.abi_rows();
    let frame = Fixture::abi_frame(&rows, &[]);
    let renderer = AbiRenderer::new();
    // SAFETY: a live renderer from `tfii_drawn_panel_renderer_create`.
    let held_before = unsafe { tfii_drawn_panel_renderer_held_bytes(renderer.0) };
    assert_eq!(held_before, 0);
    let mut destination = vec![0; the_frames_length(&fixture)];
    let (status, _) = render(
        &renderer,
        &abi_theme(),
        &fixture.abi_fonts(),
        &frame,
        &mut destination,
    );
    assert_eq!(status, TFII_DRAWN_PANEL_STATUS_OK);
    // SAFETY: as above.
    let held_after_drawing = unsafe { tfii_drawn_panel_renderer_held_bytes(renderer.0) };
    assert!(held_after_drawing >= destination.len());
    // SAFETY: as above.
    unsafe { tfii_drawn_panel_renderer_release(renderer.0) };
    // SAFETY: as above.
    let held_after_release = unsafe { tfii_drawn_panel_renderer_held_bytes(renderer.0) };
    assert_eq!(held_after_release, 0);
    // SAFETY: destroying null is documented as doing nothing, and the held
    // bytes of a null renderer are 0.
    unsafe {
        tfii_drawn_panel_renderer_destroy(ptr::null_mut());
        assert_eq!(tfii_drawn_panel_renderer_held_bytes(ptr::null()), 0);
        tfii_drawn_panel_renderer_release(ptr::null_mut());
    }
}

#[test]
fn the_frame_size_is_the_rust_apis_and_a_refused_size_is_not_written() {
    let fixture = Fixture::new();
    let (status, width_pixels, height_pixels) = frame_size(&abi_theme(), &fixture.abi_fonts(), 2.0);
    assert_eq!(status, TFII_DRAWN_PANEL_STATUS_OK);
    let expected = PanelRenderer::frame_size(
        &rust_theme(),
        &PanelFonts {
            primary: FontSource::new(fixture.font.clone(), 0),
            fallbacks: &[],
        },
        2.0,
    )
    .expect("Thyme has a size");
    assert_eq!(
        (width_pixels, height_pixels),
        (expected.width_pixels, expected.height_pixels)
    );
    let mut width_pixels = 7;
    let mut height_pixels = 7;
    // SAFETY: every pointer is live for the call; the scale is refused.
    let status = unsafe {
        tfii_drawn_panel_frame_size(
            &abi_theme(),
            fixture.abi_fonts().as_ptr(),
            1,
            4.0,
            &raw mut width_pixels,
            &raw mut height_pixels,
        )
    };
    assert_eq!(status, TFII_DRAWN_PANEL_STATUS_SCALE_OUT_OF_RANGE);
    assert_eq!((width_pixels, height_pixels), (7, 7));
    // SAFETY: null pointers are the case under test.
    let null_status = unsafe {
        tfii_drawn_panel_frame_size(
            ptr::null(),
            fixture.abi_fonts().as_ptr(),
            1,
            1.0,
            &raw mut width_pixels,
            &raw mut height_pixels,
        )
    };
    assert_eq!(null_status, TFII_DRAWN_PANEL_STATUS_NULL_ARGUMENT);
}

/// Draws a changed frame into a buffer of the right length and checks the
/// status, and that nothing was written.
fn assert_refused(
    theme: &TfiiDrawnPanelTheme,
    fonts: &[TfiiDrawnPanelFont],
    frame: &TfiiDrawnPanelFrame,
    expected_status: i32,
    what: &str,
) {
    let fixture = Fixture::new();
    let renderer = AbiRenderer::new();
    let mut destination = vec![UNTOUCHED; the_frames_length(&fixture)];
    let (status, report) = render(&renderer, theme, fonts, frame, &mut destination);
    assert_eq!(status, expected_status, "{what}");
    assert!(
        destination.iter().all(|byte| *byte == UNTOUCHED),
        "{what} wrote to the destination"
    );
    assert_eq!(
        report,
        TfiiDrawnPanelReport::default(),
        "{what} wrote a report"
    );
}

#[test]
fn every_refusal_of_a_text_or_a_count_returns_its_own_status_and_writes_nothing() {
    let (_fixture_owning_the_fonts, fonts, rows, theme) = prepared();
    let frame = Fixture::abi_frame(&rows, &[]);

    let not_utf8 = [0x66, 0xff, 0x6f];
    assert_refused(
        &theme,
        &fonts,
        &TfiiDrawnPanelFrame {
            query: bytes_as_text(&not_utf8),
            ..frame
        },
        TFII_DRAWN_PANEL_STATUS_TEXT_NOT_UTF8,
        "a query that is not UTF-8",
    );
    let too_long = vec![b'a'; MAXIMUM_QUERY_BYTES + 1];
    assert_refused(
        &theme,
        &fonts,
        &TfiiDrawnPanelFrame {
            query: bytes_as_text(&too_long),
            ..frame
        },
        TFII_DRAWN_PANEL_STATUS_TEXT_TOO_LONG,
        "a query past its bound",
    );
    // A row's detail and its neighbours are checked alike.
    let long_line = vec![b'a'; MAXIMUM_DETAIL_BYTES + 1];
    let null_line = TfiiDrawnPanelText {
        utf8: ptr::null(),
        length: 1,
    };
    for (line, status, what) in [
        (
            bytes_as_text(&not_utf8),
            TFII_DRAWN_PANEL_STATUS_TEXT_NOT_UTF8,
            "not UTF-8",
        ),
        (
            bytes_as_text(&long_line),
            TFII_DRAWN_PANEL_STATUS_TEXT_TOO_LONG,
            "past its bound",
        ),
        (
            null_line,
            TFII_DRAWN_PANEL_STATUS_NULL_ARGUMENT,
            "null with a length",
        ),
    ] {
        let mut with_detail = rows.clone();
        with_detail[0].detail = line;
        let mut with_neighbours = rows.clone();
        with_neighbours[0].neighbours = line;
        for (field, changed_rows) in [("detail", with_detail), ("neighbours", with_neighbours)] {
            assert_refused(
                &theme,
                &fonts,
                &Fixture::abi_frame(&changed_rows, &[]),
                status,
                &format!("{field} {what}"),
            );
        }
    }
    let too_many_rows = vec![rows[0]; MAXIMUM_ROWS + 1];
    assert_refused(
        &theme,
        &fonts,
        &Fixture::abi_frame(&too_many_rows, &[]),
        TFII_DRAWN_PANEL_STATUS_TOO_MANY_ROWS,
        "too many rows",
    );
    let too_many_notices = vec![text(NOTICE); MAXIMUM_NOTICES + 1];
    assert_refused(
        &theme,
        &fonts,
        &Fixture::abi_frame(&rows, &too_many_notices),
        TFII_DRAWN_PANEL_STATUS_TOO_MANY_NOTICES,
        "too many notices",
    );
}

#[test]
fn every_refusal_of_a_font_theme_selection_or_icon_returns_its_own_status() {
    let (_fixture_owning_the_fonts, fonts, rows, theme) = prepared();
    let frame = Fixture::abi_frame(&rows, &[]);
    let too_many_fonts = vec![fonts[0]; MAXIMUM_FALLBACK_FONTS + 2];
    assert_refused(
        &theme,
        &too_many_fonts,
        &frame,
        TFII_DRAWN_PANEL_STATUS_TOO_MANY_FALLBACK_FONTS,
        "too many fallback fonts",
    );
    assert_refused(
        &theme,
        &[],
        &frame,
        TFII_DRAWN_PANEL_STATUS_NO_FONTS,
        "no fonts",
    );
    let not_a_font = b"not a font";
    assert_refused(
        &theme,
        &[TfiiDrawnPanelFont {
            bytes: not_a_font.as_ptr(),
            length: not_a_font.len(),
            face_index: 0,
        }],
        &frame,
        TFII_DRAWN_PANEL_STATUS_PRIMARY_FONT_UNREADABLE,
        "a theme font that is not a font",
    );
    assert_refused(
        &TfiiDrawnPanelTheme {
            panel_fill_rgb: 0x0100_0000,
            ..theme
        },
        &fonts,
        &frame,
        TFII_DRAWN_PANEL_STATUS_COLOUR_OUT_OF_RANGE,
        "a colour past 24 bits",
    );
    assert_refused(
        &TfiiDrawnPanelTheme {
            row_pitch: 1.0,
            ..theme
        },
        &fonts,
        &frame,
        TFII_DRAWN_PANEL_STATUS_THEME_TOKEN_OUT_OF_RANGE,
        "a token past its bound",
    );
    assert_refused(
        &theme,
        &fonts,
        &TfiiDrawnPanelFrame {
            scale: f64::NAN,
            ..frame
        },
        TFII_DRAWN_PANEL_STATUS_SCALE_OUT_OF_RANGE,
        "a scale that is not a number",
    );
    assert_refused(
        &theme,
        &fonts,
        &TfiiDrawnPanelFrame {
            selected_row: 3,
            ..frame
        },
        TFII_DRAWN_PANEL_STATUS_SELECTED_ROW_OUT_OF_RANGE,
        "a selection past the rows",
    );
    let mut wrong_icon_rows = rows.clone();
    wrong_icon_rows[0].icon_length -= 4;
    assert_refused(
        &theme,
        &fonts,
        &Fixture::abi_frame(&wrong_icon_rows, &[]),
        TFII_DRAWN_PANEL_STATUS_ICON_SIZE_MISMATCH,
        "an icon of the wrong length",
    );
    let mut null_title_rows = rows.clone();
    null_title_rows[2].title.utf8 = ptr::null();
    assert_refused(
        &theme,
        &fonts,
        &Fixture::abi_frame(&null_title_rows, &[]),
        TFII_DRAWN_PANEL_STATUS_NULL_ARGUMENT,
        "a null title with a length",
    );
    assert_refused(
        &theme,
        &fonts,
        &TfiiDrawnPanelFrame {
            rows: ptr::null(),
            ..frame
        },
        TFII_DRAWN_PANEL_STATUS_NULL_ARGUMENT,
        "null rows with a count",
    );
}

#[test]
fn null_arguments_and_a_wrong_destination_are_refused_and_nothing_is_written() {
    let (fixture, fonts, rows, theme) = prepared();
    let frame = Fixture::abi_frame(&rows, &[]);
    let renderer = AbiRenderer::new();
    let length = the_frames_length(&fixture);
    let mut destination = vec![UNTOUCHED; length];
    let mut report = TfiiDrawnPanelReport::default();
    let calls: [(&str, i32); 6] = [
        // SAFETY: each call passes one null pointer, the case under test, and
        // otherwise live values.
        ("renderer", unsafe {
            tfii_drawn_panel_render(
                ptr::null_mut(),
                &raw const theme,
                fonts.as_ptr(),
                1,
                &raw const frame,
                destination.as_mut_ptr(),
                length,
                &raw mut report,
            )
        }),
        ("theme", unsafe {
            tfii_drawn_panel_render(
                renderer.0,
                ptr::null(),
                fonts.as_ptr(),
                1,
                &raw const frame,
                destination.as_mut_ptr(),
                length,
                &raw mut report,
            )
        }),
        ("fonts", unsafe {
            tfii_drawn_panel_render(
                renderer.0,
                &raw const theme,
                ptr::null(),
                1,
                &raw const frame,
                destination.as_mut_ptr(),
                length,
                &raw mut report,
            )
        }),
        ("frame", unsafe {
            tfii_drawn_panel_render(
                renderer.0,
                &raw const theme,
                fonts.as_ptr(),
                1,
                ptr::null(),
                destination.as_mut_ptr(),
                length,
                &raw mut report,
            )
        }),
        ("destination", unsafe {
            tfii_drawn_panel_render(
                renderer.0,
                &raw const theme,
                fonts.as_ptr(),
                1,
                &raw const frame,
                ptr::null_mut(),
                length,
                &raw mut report,
            )
        }),
        ("report", unsafe {
            tfii_drawn_panel_render(
                renderer.0,
                &raw const theme,
                fonts.as_ptr(),
                1,
                &raw const frame,
                destination.as_mut_ptr(),
                length,
                ptr::null_mut(),
            )
        }),
    ];
    for (argument, status) in calls {
        assert_eq!(
            status, TFII_DRAWN_PANEL_STATUS_NULL_ARGUMENT,
            "a null {argument}"
        );
    }
    assert!(destination.iter().all(|byte| *byte == UNTOUCHED));
    assert_eq!(report, TfiiDrawnPanelReport::default());
    for wrong_length in [0, 1, length - 1, length + 1] {
        let mut wrong = vec![UNTOUCHED; wrong_length];
        let (status, report) = render(&renderer, &theme, &fonts, &frame, &mut wrong);
        assert_eq!(status, TFII_DRAWN_PANEL_STATUS_DESTINATION_LENGTH_MISMATCH);
        assert!(wrong.iter().all(|byte| *byte == UNTOUCHED));
        assert_eq!(report, TfiiDrawnPanelReport::default());
    }
}

#[test]
fn a_face_is_found_by_postscript_name_and_otherwise_refused() {
    let font = theme_font();
    let find = |bytes: &[u8], name: &[u8]| {
        let mut face_index = 99;
        // SAFETY: both pointers describe live slices for the call.
        let status = unsafe {
            tfii_drawn_panel_face_index(
                bytes.as_ptr(),
                bytes.len(),
                name.as_ptr(),
                name.len(),
                &raw mut face_index,
            )
        };
        (status, face_index)
    };
    assert_eq!(
        find(&font, b"JetBrainsMono-Regular"),
        (TFII_DRAWN_PANEL_STATUS_OK, 0)
    );
    assert_eq!(
        find(b"not a font", b"JetBrainsMono-Regular"),
        (TFII_DRAWN_PANEL_STATUS_FACE_NOT_FOUND, 99)
    );
    assert_eq!(
        find(&font, &[0xff, 0xfe]),
        (TFII_DRAWN_PANEL_STATUS_TEXT_NOT_UTF8, 99)
    );
    let mut face_index = 99;
    // SAFETY: a null font is the case under test.
    let null_status = unsafe {
        tfii_drawn_panel_face_index(ptr::null(), 4, b"name".as_ptr(), 4, &raw mut face_index)
    };
    assert_eq!(face_index, 99);
    assert_eq!(null_status, TFII_DRAWN_PANEL_STATUS_NULL_ARGUMENT);
}

/// A font collection whose header claims 2^32 - 1 faces in a few bytes.
fn collection_claiming_every_face() -> Vec<u8> {
    let mut lying = b"ttcf\x00\x01\x00\x00\xff\xff\xff\xff".to_vec();
    lying.extend([0; 64]);
    lying
}

/// A collection that lies about its faces is not a font: looked up, it is
/// not found; as the theme's font it is refused; as a fallback it is
/// skipped and counted. Nothing panics, so nothing crosses the ABI.
#[test]
fn a_font_collection_claiming_more_faces_than_it_holds_is_refused_without_a_panic() {
    let lying = collection_claiming_every_face();
    let name = b"JetBrainsMono-Regular";
    let mut face_index = 99;
    // SAFETY: both pointers describe live slices for the call.
    let status = unsafe {
        tfii_drawn_panel_face_index(
            lying.as_ptr(),
            lying.len(),
            name.as_ptr(),
            name.len(),
            &raw mut face_index,
        )
    };
    assert_eq!(
        (status, face_index),
        (TFII_DRAWN_PANEL_STATUS_FACE_NOT_FOUND, 99)
    );
    let (fixture, fonts, rows, theme) = prepared();
    let frame = Fixture::abi_frame(&rows, &[]);
    let lying_font = TfiiDrawnPanelFont {
        bytes: lying.as_ptr(),
        length: lying.len(),
        face_index: 7,
    };
    assert_refused(
        &theme,
        &[lying_font],
        &frame,
        TFII_DRAWN_PANEL_STATUS_PRIMARY_FONT_UNREADABLE,
        "a lying collection as the theme's font",
    );
    let renderer = AbiRenderer::new();
    let mut destination = vec![UNTOUCHED; the_frames_length(&fixture)];
    let (status, report) = render(
        &renderer,
        &theme,
        &[fonts[0], lying_font],
        &Fixture::abi_frame(&rows, &[]),
        &mut destination,
    );
    assert_eq!(status, TFII_DRAWN_PANEL_STATUS_OK);
    assert_eq!(report.unreadable_fallback_fonts, 1);
}

/// A word reconverted within the query passes through the ABI: the typed
/// text after the marked text is drawn, the caret stands at the end of the
/// marked text, and the query and the text after it share the query's
/// bound, past which the frame is refused and nothing is written.
#[test]
fn the_text_after_the_marked_text_is_drawn_with_the_caret_before_it() {
    let (fixture, fonts, rows, theme) = prepared();
    let renderer = AbiRenderer::new();
    let draw = |after: &str| {
        let frame = TfiiDrawnPanelFrame {
            query: text("abc "),
            marked_text: text("def"),
            query_after_marked: text(after),
            ..Fixture::abi_frame(&rows, &[])
        };
        let mut destination = vec![UNTOUCHED; the_frames_length(&fixture)];
        let (status, report) = render(&renderer, &theme, &fonts, &frame, &mut destination);
        (status, report, destination)
    };
    let (status, reconverting, reconverting_pixels) = draw(" ghi");
    assert_eq!(status, TFII_DRAWN_PANEL_STATUS_OK);
    let (status, at_the_end, at_the_end_pixels) = draw("");
    assert_eq!(status, TFII_DRAWN_PANEL_STATUS_OK);
    assert_eq!(reconverting.caret, at_the_end.caret);
    assert!(
        reconverting_pixels != at_the_end_pixels,
        "the text after the marked text is drawn"
    );
    let past_bound = "a".repeat(MAXIMUM_QUERY_BYTES - "abc ".len() + 1);
    let (status, report, destination) = draw(&past_bound);
    assert_eq!(status, TFII_DRAWN_PANEL_STATUS_TEXT_TOO_LONG);
    assert_eq!(report, TfiiDrawnPanelReport::default());
    assert!(destination.iter().all(|byte| *byte == UNTOUCHED));
}

/// The theme's font with two bytes changed, found by the `font_bytes` fuzz
/// target: a chained context whose coverage table is missing, on which
/// `rustybuzz`, which shaped the text before `harfrust`, panicked.
fn font_with_a_missing_coverage_table() -> Vec<u8> {
    let mut font = theme_font();
    let length = u64::try_from(font.len()).expect("a font fits in u64");
    let position = usize::try_from((0xf5_1aff_u64 * length) >> 24).expect("within the font");
    font[position..position + 2].copy_from_slice(&[0xbf, 0x00]);
    font
}

/// The report of the fixture's frame drawn from one face alone.
fn report_drawn_from(font: &[u8], face_index: u32) -> TfiiDrawnPanelReport {
    let (_fixture, _, rows, theme) = prepared();
    let fonts = [TfiiDrawnPanelFont {
        bytes: font.as_ptr(),
        length: font.len(),
        face_index,
    }];
    let (status, width_pixels, height_pixels) = frame_size(&theme, &fonts, 2.0);
    assert_eq!(status, TFII_DRAWN_PANEL_STATUS_OK);
    let length = usize::try_from(width_pixels * height_pixels * 4).expect("a small frame");
    let mut destination = vec![UNTOUCHED; length];
    let (status, report) = render(
        &AbiRenderer::new(),
        &theme,
        &fonts,
        &Fixture::abi_frame(&rows, &[]),
        &mut destination,
    );
    assert_eq!(status, TFII_DRAWN_PANEL_STATUS_OK);
    report
}

#[test]
fn a_font_with_a_damaged_layout_table_draws_every_character() {
    let report = report_drawn_from(&font_with_a_missing_coverage_table(), 0);
    assert_eq!(report.missing_glyphs, 0);
    assert_eq!(report.undrawable_glyphs, 0);
}

/// A collection of two faces: the font, and the font with twice its units to
/// the em, so with letters half as large. They share all other tables.
fn collection_of_two_faces(font: &[u8]) -> Vec<u8> {
    const COLLECTION_HEADER_BYTES: usize = 20;
    let field = |bytes: &[u8], start: usize| {
        u32::from_be_bytes(bytes[start..start + 4].try_into().expect("four bytes"))
    };
    let in_file = |offset: usize| u32::try_from(offset).expect("a small font").to_be_bytes();
    let directory_bytes = 12 + 16 * usize::from(u16::from_be_bytes([font[4], font[5]]));
    let tables_start = COLLECTION_HEADER_BYTES + 2 * directory_bytes;
    let second_head = (tables_start + font.len()).next_multiple_of(4);
    let mut collection = b"ttcf\0\x01\0\0\0\0\0\x02".to_vec();
    collection.extend(in_file(COLLECTION_HEADER_BYTES));
    collection.extend(in_file(COLLECTION_HEADER_BYTES + directory_bytes));
    let mut head = Vec::new();
    for face in 0..2 {
        let mut directory = font[..directory_bytes].to_vec();
        for record in directory[12..].chunks_mut(16) {
            let start = usize::try_from(field(record, 8)).expect("within the font");
            let mut moved = tables_start + start;
            if &record[..4] == b"head" && face == 1 {
                let length = usize::try_from(field(record, 12)).expect("within the font");
                head = font[start..start + length].to_vec();
                moved = second_head;
            }
            record[8..12].copy_from_slice(&in_file(moved));
        }
        collection.extend(directory);
    }
    collection.extend(font);
    collection.resize(second_head, 0);
    let units_per_em = u16::from_be_bytes([head[18], head[19]]) * 2;
    head[18..20].copy_from_slice(&units_per_em.to_be_bytes());
    collection.extend(head);
    collection
}

#[test]
fn the_face_of_a_collection_that_is_asked_for_is_the_one_drawn_from() {
    let collection = collection_of_two_faces(&theme_font());
    let drawn = [0, 1].map(|face| report_drawn_from(&collection, face).result_count.width);
    assert!(drawn[0] > 0.0);
    assert!((drawn[1] * 2.0 - drawn[0]).abs() < 1e-6, "{drawn:?}");
}

/// The test of a panic while drawing is beside the library's code, since no
/// font known makes the renderer panic through the ABI.
#[test]
fn the_header_says_that_a_caught_panic_may_leave_part_of_a_frame() {
    let header = std::fs::read_to_string(crate_file("include/tfii_drawn_panel.h"))
        .expect("reading include/tfii_drawn_panel.h")
        .split_whitespace()
        .filter(|word| *word != "*")
        .collect::<Vec<_>>()
        .join(" ");
    assert!(
        header.contains("after TFII_DRAWN_PANEL_STATUS_INTERNAL_FAILURE the destination may"),
        "the header states the one status after which the destination may be written"
    );
}

// The header agrees with the library.

fn source_text() -> String {
    std::fs::read_to_string(crate_file("src/drawn_panel.rs")).expect("reading src/drawn_panel.rs")
}

/// The header without its comments.
fn header_code() -> String {
    let text = std::fs::read_to_string(crate_file("include/tfii_drawn_panel.h"))
        .expect("reading include/tfii_drawn_panel.h");
    let mut code = String::new();
    let mut rest = text.as_str();
    while let Some(comment_start) = rest.find("/*") {
        code.push_str(&rest[..comment_start]);
        let after = &rest[comment_start..];
        let comment_end = after.find("*/").expect("every comment is closed");
        rest = &after[comment_end + 2..];
    }
    code.push_str(rest);
    code
}

/// Every `pub const TFII_DRAWN_PANEL_...: type = value;` in the source.
fn library_values() -> BTreeMap<String, i64> {
    source_text()
        .lines()
        .filter_map(|line| line.trim().strip_prefix("pub const TFII_DRAWN_PANEL_"))
        .map(|definition| {
            let (name, rest) = definition.split_once(':').expect("a typed constant");
            let value = rest
                .split_once('=')
                .expect("a value")
                .1
                .trim()
                .trim_end_matches(';');
            let value = value.parse().unwrap_or_else(|_| {
                panic!("TFII_DRAWN_PANEL_{name} is not written as a number: {value}")
            });
            (format!("TFII_DRAWN_PANEL_{}", name.trim()), value)
        })
        .collect()
}

fn header_values() -> BTreeMap<String, i64> {
    header_code()
        .lines()
        .filter_map(|line| line.trim().strip_prefix("#define TFII_DRAWN_PANEL_"))
        .filter_map(|definition| {
            let mut words = definition.split_whitespace();
            let name = words.next().expect("a name");
            // The include guard defines a name with no value.
            let written = words.next()?;
            let value = written
                .trim_end_matches('u')
                .parse()
                .unwrap_or_else(|_| panic!("TFII_DRAWN_PANEL_{name} is not a number: {written}"));
            Some((format!("TFII_DRAWN_PANEL_{name}"), value))
        })
        .collect()
}

#[test]
fn the_header_defines_the_same_values_as_the_library() {
    let library = library_values();
    assert!(library.len() >= 16, "values found: {library:?}");
    assert_eq!(header_values(), library);
}

/// The C type the header must use for each Rust type the ABI exposes.
fn c_type(rust_type: &str) -> String {
    let rust_type = rust_type.trim();
    let scalar = |name: &str| match name {
        "u32" => "uint32_t".to_owned(),
        "i32" => "int32_t".to_owned(),
        "usize" => "size_t".to_owned(),
        "f64" => "double".to_owned(),
        "u8" => "uint8_t".to_owned(),
        structure if structure.starts_with("TfiiDrawnPanel") => structure.to_owned(),
        unknown => panic!("the ABI exposes {unknown}, which has no C type here"),
    };
    if let Some(pointee) = rust_type.strip_prefix("*const ") {
        format!("const {}*", scalar(pointee))
    } else if let Some(pointee) = rust_type.strip_prefix("*mut ") {
        format!("{}*", scalar(pointee))
    } else if rust_type.is_empty() {
        "void".to_owned()
    } else {
        scalar(rust_type)
    }
}

/// A declaration with its spaces made single, and none beside a `*`, a
/// bracket or a semicolon, so the header's spacing and the one built here
/// compare equal.
fn normalised(declaration: &str) -> String {
    const TIGHT: [char; 4] = ['*', '(', ')', ';'];
    let single_spaced: Vec<char> = declaration
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .collect();
    let mut kept = String::with_capacity(single_spaced.len());
    for (position, character) in single_spaced.iter().enumerate() {
        let beside_tight = position
            .checked_sub(1)
            .and_then(|before| single_spaced.get(before))
            .into_iter()
            .chain(single_spaced.get(position + 1))
            .any(|neighbour| TIGHT.contains(neighbour));
        if *character != ' ' || !beside_tight {
            kept.push(*character);
        }
    }
    kept
}

/// Every `#[repr(C)] pub struct` in the source, as `name: [field
/// declarations]` in C.
fn library_structures() -> BTreeMap<String, Vec<String>> {
    let source = source_text();
    let mut structures = BTreeMap::new();
    for (start, _) in source.match_indices("#[repr(C)]") {
        let after = &source[start..];
        let Some(struct_start) = after.find("pub struct ") else {
            continue;
        };
        let declaration = &after[struct_start + "pub struct ".len()..];
        let (name, body) = declaration.split_once('{').expect("a braced structure");
        let body = &body[..body.find('}').expect("a closed structure")];
        let fields = body
            .lines()
            .map(str::trim)
            .filter(|line| line.starts_with("pub "))
            .map(|line| {
                let (field, rust_type) = line
                    .trim_start_matches("pub ")
                    .trim_end_matches(',')
                    .split_once(':')
                    .expect("a typed field");
                normalised(&format!("{} {};", c_type(rust_type), field.trim()))
            })
            .collect();
        structures.insert(name.trim().to_owned(), fields);
    }
    structures
}

/// Every `typedef struct Name { ... } Name;` in the header, likewise, and
/// every opaque `typedef struct Name Name;` with no fields.
fn header_structures() -> BTreeMap<String, Vec<String>> {
    let code = header_code();
    let mut structures = BTreeMap::new();
    for piece in code.split("typedef struct ").skip(1) {
        let name = piece
            .split(|character: char| !(character.is_ascii_alphanumeric() || character == '_'))
            .next()
            .expect("a name")
            .to_owned();
        let fields = match (piece.find('{'), piece.find(';')) {
            (Some(open), Some(first_semicolon)) if open < first_semicolon => {
                let body = &piece[open + 1..piece.find('}').expect("a closed structure")];
                body.split(';')
                    .map(str::trim)
                    .filter(|field| !field.is_empty())
                    .map(|field| normalised(&format!("{field};")))
                    .collect()
            }
            _ => Vec::new(),
        };
        structures.insert(name, fields);
    }
    structures
}

#[test]
fn the_header_declares_every_structure_with_the_same_fields_in_the_same_order() {
    let mut library = library_structures();
    library.insert("TfiiDrawnPanelRenderer".to_owned(), Vec::new());
    assert!(library.len() >= 8, "structures found: {library:?}");
    assert_eq!(header_structures(), library);
}

/// Every exported function in the source, as its C declaration.
fn library_declarations() -> Vec<String> {
    const EXPORTED: &str = "extern \"C\" fn ";
    let source = source_text();
    let mut declarations = Vec::new();
    // Each exported function's signature runs from its name to its body.
    for piece in source.split(EXPORTED).skip(1) {
        let (unspaced, _) = piece.split_once('{').expect("every function has a body");
        let signature = unspaced.split_whitespace().collect::<Vec<_>>().join(" ");
        let (name, after_name) = signature.split_once('(').expect("a parameter list");
        let (parameter_list, return_part) = after_name.rsplit_once(')').expect("a closed list");
        let mut c_parameters = Vec::new();
        for parameter in parameter_list.split(',').map(str::trim) {
            if let Some((parameter_name, rust_type)) = parameter.split_once(':') {
                c_parameters.push(format!("{} {}", c_type(rust_type), parameter_name.trim()));
            }
        }
        if c_parameters.is_empty() {
            c_parameters.push("void".to_owned());
        }
        let c_return = c_type(return_part.trim().trim_start_matches("->").trim());
        let declaration = format!("{c_return} {}({});", name.trim(), c_parameters.join(", "));
        declarations.push(normalised(&declaration));
    }
    declarations.sort();
    declarations
}

fn header_declarations() -> Vec<String> {
    // Preprocessor lines and the C++ guard's braces are not declarations.
    let mut code = String::new();
    for line in header_code().lines() {
        let is_directive = line.trim_start().starts_with('#');
        let is_guard = line.contains("extern \"C\" {") || line.trim() == "}";
        if !is_directive && !is_guard {
            code.push_str(line);
            code.push(' ');
        }
    }
    let mut declarations = Vec::new();
    for statement in code.split(';') {
        // A function declaration has a parameter list; a type has none, or
        // is a typedef.
        if statement.contains('(') && !statement.contains("typedef") {
            declarations.push(normalised(&(statement.trim().to_owned() + ";")));
        }
    }
    declarations.sort_unstable();
    declarations
}

/// The exported functions with the C types the header gives them; a changed
/// parameter or return type in the library fails to compile here.
type CreateFunction = extern "C" fn() -> *mut TfiiDrawnPanelRenderer;
type DestroyFunction = unsafe extern "C" fn(*mut TfiiDrawnPanelRenderer);
type HeldBytesFunction = unsafe extern "C" fn(*const TfiiDrawnPanelRenderer) -> usize;
type FrameSizeFunction = unsafe extern "C" fn(
    *const TfiiDrawnPanelTheme,
    *const TfiiDrawnPanelFont,
    usize,
    f64,
    *mut u32,
    *mut u32,
) -> i32;
type RenderFunction = unsafe extern "C" fn(
    *mut TfiiDrawnPanelRenderer,
    *const TfiiDrawnPanelTheme,
    *const TfiiDrawnPanelFont,
    usize,
    *const TfiiDrawnPanelFrame,
    *mut u8,
    usize,
    *mut TfiiDrawnPanelReport,
) -> i32;
type FaceIndexFunction = unsafe extern "C" fn(*const u8, usize, *const u8, usize, *mut u32) -> i32;

#[test]
fn the_header_declares_exactly_the_exported_functions_with_their_types() {
    let exported: [usize; 7] = [
        tfii_drawn_panel_renderer_create as CreateFunction as usize,
        tfii_drawn_panel_renderer_destroy as DestroyFunction as usize,
        tfii_drawn_panel_renderer_held_bytes as HeldBytesFunction as usize,
        tfii_drawn_panel_renderer_release as DestroyFunction as usize,
        tfii_drawn_panel_frame_size as FrameSizeFunction as usize,
        tfii_drawn_panel_render as RenderFunction as usize,
        tfii_drawn_panel_face_index as FaceIndexFunction as usize,
    ];
    assert!(exported.iter().all(|address| *address != 0));
    let library = library_declarations();
    assert_eq!(
        library.len(),
        exported.len(),
        "exported functions found: {library:?}"
    );
    assert_eq!(header_declarations(), library);
}
