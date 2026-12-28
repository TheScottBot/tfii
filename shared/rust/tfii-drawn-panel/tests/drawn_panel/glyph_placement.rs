//! Glyphs stand where the font's own tables put them: its units to the em,
//! and what its layout tables add to a glyph's place.

use tfii_drawn_panel::{FontSource, PanelFonts, PanelRenderer, PanelTheme, RenderedFrame};

use crate::altered_fonts::{having_only, moving_the_letter_a, with_units_per_em};
use crate::support::{FrameFixture, jetbrains_mono, row, thyme_theme, vendored_fonts};

/// Titles of 20 pixels, so that 50 of the vendored font's 1,000 units are one.
fn theme() -> PanelTheme {
    PanelTheme {
        title_font_size: 20.0,
        ..thyme_theme()
    }
}

/// A frame with one row of one title, and its pixels in rows.
fn draw_title(font: Vec<u8>, title: &str) -> (RenderedFrame, Vec<Vec<u8>>) {
    let fonts = PanelFonts {
        primary: FontSource::new(font, 0),
        fallbacks: &[],
    };
    let drawn = FrameFixture {
        rows: vec![row(title, &[], None)],
        ..FrameFixture::default()
    }
    .draw(&mut PanelRenderer::new(), &theme(), &fonts, 1.0)
    .expect("the frame draws");
    let row_bytes =
        drawn.pixels.len() / usize::try_from(drawn.report.size.height_pixels).expect("small");
    let rows = drawn.pixels.chunks(row_bytes).map(<[u8]>::to_vec).collect();
    (drawn, rows)
}

#[test]
fn a_glyph_a_font_moves_to_the_right_is_drawn_there() {
    // A letter of the vendored font takes 600 units, as a space does.
    let moved = moving_the_letter_a(jetbrains_mono(), [600, 0]);
    let (_, expected) = draw_title(jetbrains_mono().to_vec(), " A");
    let (_, unmoved) = draw_title(jetbrains_mono().to_vec(), "A ");
    let (_, drawn) = draw_title(moved, "A ");
    assert!(expected != unmoved, "a space moves nothing");
    assert!(
        drawn == expected,
        "the letter is not where its font puts it"
    );
}

#[test]
fn a_glyph_a_font_moves_up_is_drawn_there() {
    let moved = moving_the_letter_a(jetbrains_mono(), [0, 200]);
    let (_, blank) = draw_title(jetbrains_mono().to_vec(), "");
    let (_, unmoved) = draw_title(jetbrains_mono().to_vec(), "A");
    let (_, drawn) = draw_title(moved, "A");
    let inked = |rows: &[Vec<u8>]| -> Vec<usize> {
        (0..rows.len())
            .filter(|row| rows[*row] != blank[*row])
            .collect()
    };
    let raised: Vec<usize> = inked(&unmoved).iter().map(|row| row - 4).collect();
    assert_ne!(raised.len(), 0);
    assert_eq!(inked(&drawn), raised);
}

/// Twice the units to the em make each letter half as wide.
#[test]
fn text_is_as_wide_as_its_font_s_units_make_it() {
    let (usual, _) = draw_title(jetbrains_mono().to_vec(), "");
    let (halved, _) = draw_title(with_units_per_em(jetbrains_mono(), 2000), "");
    let [usual, halved] = [usual, halved].map(|drawn| drawn.report.result_count.width);
    assert!(usual > 0.0);
    assert!((halved * 2.0 - usual).abs() < 1e-6, "{halved} and {usual}");
}

/// A bracket belongs to no script, so between Chinese letters and between
/// Hebrew ones it differs in its direction alone, and each needs its own
/// shaping plan.
#[test]
fn a_piece_met_in_both_directions_is_shaped_in_each() {
    let others = having_only(jetbrains_mono(), &['\u{4f1a}', '\u{5d0}']);
    let fallbacks = [FontSource::new(others, 0)];
    let fonts = PanelFonts {
        fallbacks: &fallbacks,
        ..vendored_fonts()
    };
    let drawn = FrameFixture {
        rows: vec![
            row("\u{4f1a}(\u{4f1a}", &[], None),
            row("\u{5d0}(\u{5d0}", &[], None),
        ],
        ..FrameFixture::default()
    }
    .draw(&mut PanelRenderer::new(), &theme(), &fonts, 1.0)
    .expect("the frame draws");
    assert_eq!(drawn.report.missing_glyphs, 0);
}
