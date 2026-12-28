//! A font is read where the caller has it and never copied, however large
//! its file: `Apple Color Emoji` is close to 200 MB. Counting allocations
//! needs a global allocator, which needs `unsafe`, so this is here and not
//! beside the renderer. It is the one test in its binary, since it counts
//! every thread's allocations.
#![allow(unsafe_code)]

use std::alloc::{GlobalAlloc, Layout, System};
use std::path::Path;
use std::ptr;
use std::sync::atomic::{AtomicUsize, Ordering};

use tfii_drawn_panel_ffi::{
    TFII_DRAWN_PANEL_STATUS_OK, TfiiDrawnPanelFont, TfiiDrawnPanelFrame, TfiiDrawnPanelReport,
    TfiiDrawnPanelText, tfii_drawn_panel_frame_size, tfii_drawn_panel_render,
    tfii_drawn_panel_renderer_create, tfii_drawn_panel_renderer_destroy,
};

#[path = "support/abi_theme.rs"]
mod abi_theme;

/// The largest single allocation asked for since it was last set to 0.
static LARGEST_ALLOCATION: AtomicUsize = AtomicUsize::new(0);

struct MeasuringAllocator;

// SAFETY: every call is passed straight to the system allocator with the
// same arguments; measuring touches only an atomic number. `alloc_zeroed`
// and `realloc` are the trait's own, which call `alloc`.
unsafe impl GlobalAlloc for MeasuringAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        LARGEST_ALLOCATION.fetch_max(layout.size(), Ordering::Relaxed);
        // SAFETY: the caller's contract for `alloc` is passed on unchanged.
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        // SAFETY: as for `alloc`.
        unsafe { System.dealloc(pointer, layout) }
    }
}

#[global_allocator]
static MEASURING_ALLOCATOR: MeasuringAllocator = MeasuringAllocator;

/// Far more than a frame needs in one piece, so a copy stands out.
const LARGE_FONT_BYTES: usize = 64 << 20;

fn text(written: &str) -> TfiiDrawnPanelText {
    TfiiDrawnPanelText {
        utf8: written.as_ptr(),
        length: written.len(),
    }
}

#[test]
fn drawing_with_a_large_font_allocates_nothing_near_its_size() {
    let font_file = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../third_party/jetbrainsmono/JetBrainsMono-Regular.ttf");
    // Bytes after a font's tables are not part of any, so it reads the same.
    let mut font = std::fs::read(font_file).expect("the vendored theme font is readable");
    font.resize(LARGE_FONT_BYTES, 0);
    let listed = || TfiiDrawnPanelFont {
        bytes: font.as_ptr(),
        length: font.len(),
        face_index: 0,
    };
    // The theme's font, and a fallback read for a character it lacks.
    let fonts = [listed(), listed()];
    let theme = abi_theme::abi_theme();
    let frame = TfiiDrawnPanelFrame {
        query: text("report \u{4f1a}"),
        marked_text: text(""),
        query_after_marked: text(""),
        placeholder: text(""),
        result_count: text(""),
        rows: ptr::null(),
        row_count: 0,
        has_selection: 0,
        selected_row: 0,
        scroll_anchor_row: 0,
        notices: ptr::null(),
        notice_count: 0,
        scale: 1.0,
    };
    let (mut width, mut height) = (0, 0);
    // SAFETY: every pointer is to a live local value of the length given.
    let status = unsafe {
        tfii_drawn_panel_frame_size(
            &raw const theme,
            fonts.as_ptr(),
            fonts.len(),
            1.0,
            &raw mut width,
            &raw mut height,
        )
    };
    assert_eq!(status, TFII_DRAWN_PANEL_STATUS_OK);
    let pixel_count = usize::try_from(width * height).expect("a small frame");
    let mut destination = vec![0_u8; pixel_count * 4];
    let mut report = TfiiDrawnPanelReport::default();
    LARGEST_ALLOCATION.store(0, Ordering::Relaxed);
    let renderer = tfii_drawn_panel_renderer_create();
    // SAFETY: as above, and the renderer is live and used by nothing else.
    let status = unsafe {
        tfii_drawn_panel_render(
            renderer,
            &raw const theme,
            fonts.as_ptr(),
            fonts.len(),
            &raw const frame,
            destination.as_mut_ptr(),
            destination.len(),
            &raw mut report,
        )
    };
    let largest = LARGEST_ALLOCATION.load(Ordering::Relaxed);
    // SAFETY: the renderer is live, and is not used again.
    unsafe { tfii_drawn_panel_renderer_destroy(renderer) };
    assert_eq!(status, TFII_DRAWN_PANEL_STATUS_OK);
    assert_eq!(report.unreadable_fallback_fonts, 0);
    assert_eq!(report.missing_glyphs, 1);
    assert!(largest > 0);
    assert!(
        largest < LARGE_FONT_BYTES / 4,
        "one allocation of {largest} bytes"
    );
}
