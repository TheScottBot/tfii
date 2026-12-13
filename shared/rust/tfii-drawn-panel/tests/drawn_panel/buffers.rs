//! Buffers are kept only while shown (section 13, WE14): what the renderer
//! keeps between frames is given back on release, and stays within its
//! bound however much is drawn.

use tfii_drawn_panel::{MAXIMUM_CACHED_GLYPH_BYTES, PanelRenderer, PanelTheme};

use crate::support::{FrameFixture, golden_states, row, thyme_theme, vendored_fonts};

#[test]
fn releasing_gives_back_every_byte_kept_between_frames_and_the_next_frame_is_the_same() {
    let theme = thyme_theme();
    let fonts = vendored_fonts();
    let mut renderer = PanelRenderer::new();
    assert_eq!(renderer.held_bytes(), 0, "a new renderer holds nothing");
    let (_, fixture) = &golden_states()[1];
    let before_release = fixture
        .draw(&mut renderer, &theme, &fonts, 2.0)
        .expect("the results state draws");
    assert!(
        renderer.held_bytes() > 0,
        "the renderer keeps the background and glyphs between frames"
    );
    renderer.release();
    assert_eq!(renderer.held_bytes(), 0, "release gave back everything");
    let after_release = fixture
        .draw(&mut renderer, &theme, &fonts, 2.0)
        .expect("the results state draws again");
    assert!(before_release.pixels == after_release.pixels);
}

#[test]
fn whatever_is_typed_the_glyphs_kept_stay_within_their_bound() {
    // The largest glyphs there are, at the largest scale, so a few hundred
    // distinct ones pass the bound and the cache must empty itself.
    let theme = PanelTheme {
        panel_width: 1600.0,
        query_font_size: 72.0,
        title_font_size: 72.0,
        ..thyme_theme()
    };
    let fonts = vendored_fonts();
    let mut renderer = PanelRenderer::new();
    let background_bytes = PanelRenderer::frame_size(&theme, &fonts, 3.0)
        .expect("the theme has a size at 300%")
        .buffer_length();
    let characters: Vec<char> = (0x21_u32..0x2600)
        .filter_map(char::from_u32)
        .filter(|character| !character.is_control())
        .collect();
    let mut previously_held = 0;
    let mut emptied = false;
    for chunk in characters.chunks(30) {
        let text: String = chunk.iter().collect();
        let fixture = FrameFixture {
            query: text.clone(),
            rows: vec![row(&text, &[], None)],
            ..FrameFixture::default()
        };
        fixture
            .draw(&mut renderer, &theme, &fonts, 3.0)
            .expect("any printable text draws");
        let held = renderer.held_bytes();
        assert!(
            held <= background_bytes + MAXIMUM_CACHED_GLYPH_BYTES,
            "held {held} bytes"
        );
        emptied |= held < previously_held;
        previously_held = held;
    }
    assert!(
        emptied,
        "the glyph cache never reached its bound, so this proved nothing"
    );
}
