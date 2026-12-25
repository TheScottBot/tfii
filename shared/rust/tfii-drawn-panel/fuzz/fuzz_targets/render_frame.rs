//! Any bytes, read as a theme, a panel state and a scale, either are refused
//! with a reason or draw a frame of exactly the size the renderer states,
//! and a renderer that drew them draws the next frame as a fresh one does.
//! Values are mostly within their bounds, so drawing is reached, and
//! sometimes past them, so every refusal is reached too.

#![no_main]

use libfuzzer_sys::fuzz_target;
use tfii_drawn_panel::{
    FontSource, FrameReport, PanelFonts, PanelFrame, PanelRenderer, PanelRow, RowIcon,
};

mod fuzz_input;

use fuzz_input::{ByteReader, THEME_FONT, theme_from, whole};

fuzz_target!(|bytes: &[u8]| {
    let mut reader = ByteReader { remaining: bytes };
    let theme = theme_from(&mut reader);
    let scale = reader.token(1.0, 2.0);
    let side = (theme.icon_size * scale).round();
    let icon_pixels = vec![
        0x80;
        if side.is_finite() && side > 0.0 && side < 512.0 {
            whole(side.min(64.0)) as usize * whole(side.min(64.0)) as usize * 4
        } else {
            0
        }
    ];
    let row_count = usize::from(reader.byte() % 24);
    let mut rows = Vec::with_capacity(row_count);
    for _ in 0..row_count {
        let with_icon = reader.byte() % 2 == 0;
        rows.push(PanelRow {
            title: reader.text(160),
            detail: reader.text(120),
            neighbours: reader.text(120),
            unavailable: reader.byte() % 3 == 0,
            icon: with_icon.then_some(RowIcon {
                side_pixels: whole(side.min(64.0)),
                premultiplied_bgra: &icon_pixels,
            }),
        });
    }
    let notice_count = usize::from(reader.byte() % 4);
    let notices: Vec<&str> = (0..notice_count).map(|_| reader.text(200)).collect();
    let selection = reader.byte();
    let frame = PanelFrame {
        query: reader.text(120),
        marked_text: reader.text(16),
        query_after_marked: reader.text(24),
        placeholder: "Search windows and tabs",
        result_count: reader.text(24),
        rows: &rows,
        selected_row: (selection % 4 != 0).then_some(usize::from(selection) % (row_count + 1)),
        scroll_anchor_row: usize::from(reader.byte()),
        notices: &notices,
        scale,
    };
    let fonts = PanelFonts {
        primary: FontSource {
            bytes: THEME_FONT,
            face_index: 0,
        },
        fallbacks: &[],
    };
    let mut renderer = PanelRenderer::new();
    match renderer.render(&theme, &fonts, &frame) {
        Ok(first) => {
            assert_eq!(first.pixels.len(), first.report.size.buffer_length());
            check_rows_are_whole(&first.report, &frame);
            let again = renderer
                .render(&theme, &fonts, &frame)
                .expect("a frame that drew once draws again");
            assert!(
                again.pixels == first.pixels,
                "a reused renderer drew differently"
            );
            renderer.release();
            assert_eq!(renderer.held_bytes(), 0);
        }
        Err(refusal) => {
            assert!(!refusal.to_string().is_empty());
        }
    }
});

/// Every row drawn stands whole inside the list, the selected one among them
/// unless the notices left no room.
fn check_rows_are_whole(report: &FrameReport, frame: &PanelFrame) {
    let shown = report.first_visible_row..report.first_visible_row + report.visible_row_count;
    assert!(shown.end <= frame.rows.len());
    let list_bottom = report.list.top + report.list.height;
    for index in 0..report.visible_row_count {
        let slot = report.row_geometry(frame.rows, index).slot;
        assert!(slot.top >= report.list.top);
        assert!(
            slot.top + slot.height <= list_bottom + 0.01,
            "a row is cut off"
        );
    }
    if let Some(selected) = frame.selected_row {
        assert!(shown.is_empty() || shown.contains(&selected));
    }
}
