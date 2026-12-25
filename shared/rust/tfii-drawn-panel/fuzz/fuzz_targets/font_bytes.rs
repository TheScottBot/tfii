//! Any bytes, read as a font file or as the theme's font with some of its
//! bytes changed, are looked up by PostScript name, drawn from as a
//! fallback font and drawn from as the theme's font, and never panic: a
//! face that cannot be read is not found, skipped and counted as a
//! fallback, and refused as the theme's font. The titles reach for every
//! kind of glyph a fallback is asked for: outlines, CJK, Arabic, which is
//! shaped, and colour emoji, whose images are embedded PNGs.

#![no_main]

use libfuzzer_sys::fuzz_target;
use tfii_drawn_panel::{
    DrawnPanelError, FontSource, PanelFonts, PanelFrame, PanelRenderer, PanelRow,
    face_index_for_postscript_name,
};

mod fuzz_input;

use fuzz_input::{ByteReader, THEME_FONT, theme_from};

/// Read as a theme, every token at its minimum: the smallest frame.
const SMALLEST_THEME: [u8; 128] = {
    let mut theme_bytes = [0; 128];
    let mut position = 0;
    while position < theme_bytes.len() {
        theme_bytes[position] = 2;
        position += 2;
    }
    theme_bytes
};

/// Titles drawing from a fallback font in every way one is drawn from.
const TITLES: [&str; 4] = [
    "Quarterly report, final",
    "\u{4f1a}\u{8bae}\u{8bb0}\u{5f55}",
    "\u{62a}\u{642}\u{631}\u{64a}\u{631} 2026",
    "\u{1f680} \u{1fae0} \u{1f469}\u{1f3fd}\u{200d}\u{1f4bb}",
];

/// The font under test: the input's bytes as they are, or the theme's font
/// with bytes changed at places the input chooses, which reaches deeper
/// into its tables than bytes made from nothing do.
fn font_from(reader: &mut ByteReader) -> Vec<u8> {
    if reader.byte() % 2 == 0 {
        return reader.remaining.to_vec();
    }
    let mut font = THEME_FONT.to_vec();
    while reader.remaining.len() >= 5 {
        let place = u32::from_be_bytes([0, reader.byte(), reader.byte(), reader.byte()]);
        let position = usize::try_from(u64::from(place) * font.len() as u64 >> 24).unwrap_or(0);
        let replacement = [reader.byte(), reader.byte()];
        for (offset, replacing) in replacement.into_iter().enumerate() {
            if let Some(changed) = font.get_mut(position + offset) {
                *changed = replacing;
            }
        }
    }
    font
}

fuzz_target!(|bytes: &[u8]| {
    let mut reader = ByteReader { remaining: bytes };
    let theme = theme_from(&mut ByteReader {
        remaining: &SMALLEST_THEME,
    });
    let name = reader.text(64).to_owned();
    let face_index = u32::from(reader.byte() % 4);
    let font = font_from(&mut reader);
    let _ = face_index_for_postscript_name(&font, &name);
    let rows: Vec<PanelRow> = TITLES
        .iter()
        .map(|title| PanelRow {
            title,
            detail: title,
            neighbours: "",
            unavailable: false,
            icon: None,
        })
        .collect();
    let frame = PanelFrame {
        query: TITLES[2],
        marked_text: "",
        query_after_marked: "",
        placeholder: "Search windows and tabs",
        result_count: "4 results",
        rows: &rows,
        selected_row: Some(0),
        scroll_anchor_row: 0,
        notices: &[],
        scale: 1.0,
    };
    let fuzzed = FontSource {
        bytes: &font,
        face_index,
    };
    let theme_font = FontSource {
        bytes: THEME_FONT,
        face_index: 0,
    };
    let fallbacks = [fuzzed];
    let as_fallback = PanelFonts {
        primary: theme_font,
        fallbacks: &fallbacks,
    };
    let drawn = PanelRenderer::new()
        .render(&theme, &as_fallback, &frame)
        .expect("a frame whose theme font is sound draws, whatever its fallback");
    assert!(drawn.report.unreadable_fallback_fonts <= 1);
    let as_theme_font = PanelFonts {
        primary: fuzzed,
        fallbacks: &[],
    };
    match PanelRenderer::new().render(&theme, &as_theme_font, &frame) {
        Ok(_) | Err(DrawnPanelError::PrimaryFontUnreadable) => {}
        Err(refusal) => panic!("a font was refused for something else: {refusal}"),
    }
});
