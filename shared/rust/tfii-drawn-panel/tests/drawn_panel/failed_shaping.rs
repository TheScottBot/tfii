//! A font that has a text's characters and yet cannot shape it: nothing of
//! the text vanishes. A later font draws it, or it is drawn as empty boxes
//! and counted as missing, and a fallback font that failed is counted.

use tfii_drawn_panel::{
    FontSource, PanelFonts, PanelFrame, PanelRenderer, RenderedFrame, visual_cluster_order,
};

use crate::altered_fonts::{
    UNICODE_FULL, WINDOWS_FULL_UNICODE, drawing_only, failing_to_shape, having_only,
    having_only_maps, with_units_per_em,
};
use crate::support::{FrameFixture, jetbrains_mono, row, thyme_theme, vendored_fonts};

/// Characters the theme's font lacks.
const CHINESE: [char; 2] = ['\u{4f1a}', '\u{8bae}'];
const CHINESE_TITLE: &str = "\u{4f1a}\u{8bae} \u{4f1a}";

fn draw_title(primary: &FontSource, fallbacks: &[FontSource], title: &str) -> RenderedFrame {
    FrameFixture {
        query: "report".to_owned(),
        rows: vec![row(title, &["Window"], None)],
        ..FrameFixture::default()
    }
    .draw_with(primary, fallbacks)
}

impl FrameFixture {
    fn draw_with(&self, primary: &FontSource, fallbacks: &[FontSource]) -> RenderedFrame {
        let fonts = PanelFonts {
            primary: primary.clone(),
            fallbacks,
        };
        self.draw(&mut PanelRenderer::new(), &thyme_theme(), &fonts, 1.0)
            .expect("the frame draws")
    }
}

/// Frames whose texts are shaped only once: the query, the marked text and
/// the text after it.
fn typed_frames(typed: &str) -> [FrameFixture; 3] {
    let blank = FrameFixture {
        query: "a".to_owned(),
        marked_text: "b".to_owned(),
        ..FrameFixture::default()
    };
    [
        FrameFixture {
            query: typed.to_owned(),
            ..blank.clone()
        },
        FrameFixture {
            marked_text: typed.to_owned(),
            ..blank.clone()
        },
        FrameFixture {
            query_after_marked: typed.to_owned(),
            ..blank
        },
    ]
}

fn theme_font() -> FontSource {
    vendored_fonts().primary
}

fn failing_theme_font() -> FontSource {
    FontSource::new(failing_to_shape(jetbrains_mono()), 0)
}

fn fallback_with_chinese() -> FontSource {
    FontSource::new(having_only(jetbrains_mono(), &CHINESE), 0)
}

fn failing_fallback_with_chinese() -> FontSource {
    let failing = failing_to_shape(jetbrains_mono());
    FontSource::new(having_only(&failing, &CHINESE), 0)
}

#[test]
fn text_a_fallback_font_cannot_shape_is_drawn_from_the_next_and_the_font_is_counted() {
    let sound = [fallback_with_chinese()];
    let failing_first = [failing_fallback_with_chinese(), fallback_with_chinese()];
    let expected = draw_title(&theme_font(), &sound, CHINESE_TITLE);
    let drawn = draw_title(&theme_font(), &failing_first, CHINESE_TITLE);
    assert_eq!(expected.report.unreadable_fallback_fonts, 0);
    assert_eq!(expected.report.missing_glyphs, 0);
    assert_eq!(drawn.report.unreadable_fallback_fonts, 1);
    assert_eq!(drawn.report.missing_glyphs, 0);
    assert!(drawn.pixels == expected.pixels, "the text was not drawn");
}

#[test]
fn text_the_only_font_with_it_cannot_shape_is_drawn_as_boxes_and_counted_missing() {
    let without = draw_title(&theme_font(), &[], CHINESE_TITLE);
    let drawn = draw_title(
        &theme_font(),
        &[failing_fallback_with_chinese()],
        CHINESE_TITLE,
    );
    assert!(without.report.missing_glyphs >= 3);
    assert_eq!(drawn.report.missing_glyphs, without.report.missing_glyphs);
    assert_eq!(drawn.report.unreadable_fallback_fonts, 1);
    assert!(drawn.pixels == without.pixels, "the boxes were not drawn");
}

/// The theme's font draws what it can until it fails, and is then left out
/// of the frame: a fallback draws the rest.
#[test]
fn text_the_theme_font_cannot_shape_is_drawn_from_a_fallback() {
    let title = "Report A, final";
    let expected = draw_title(&theme_font(), &[], title);
    let drawn = draw_title(&failing_theme_font(), &[theme_font()], title);
    assert_eq!(drawn.report.missing_glyphs, 0);
    assert_eq!(drawn.report.unreadable_fallback_fonts, 0);
    assert!(drawn.pixels == expected.pixels, "the text was not drawn");
}

/// With no other font, each letter is a box from the theme's font, as wide
/// as the box of a character no font has; spaces and marks are not boxes.
#[test]
fn text_the_theme_font_cannot_shape_is_drawn_as_boxes_when_no_other_font_has_it() {
    let failing = failing_theme_font();
    let empty = draw_title(&failing, &[], "");
    let drawn = draw_title(&failing, &[], "A\u{200e} A\u{301}A");
    let boxes = draw_title(&theme_font(), &[], "\u{4f1a} \u{4f1a}\u{4f1a}");
    let failed = drawn.report.missing_glyphs - empty.report.missing_glyphs;
    // The line under the title is boxes too, once the font has failed.
    assert_eq!(failed, 3 + 6);
    assert_eq!(boxes.report.missing_glyphs, 3);
    let title_rows = |frame: &RenderedFrame| {
        let row_bytes = usize::try_from(frame.report.size.width_pixels).expect("small") * 4;
        let row = frame.report.row_geometry(&[], 0);
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "within a small frame"
        )]
        let baseline = row.baselines.title.round() as usize;
        let selection_free = baseline - 8..baseline;
        frame.pixels[selection_free.start * row_bytes..selection_free.end * row_bytes].to_vec()
    };
    assert!(title_rows(&drawn) == title_rows(&boxes));
    assert!(title_rows(&drawn) != title_rows(&empty));
}

/// Some fonts, `Chalkduster` among them, have characters in one of their
/// maps and not in the one text is shaped with. Such a font is not chosen for
/// them, which would draw boxes, and a later font that has them is.
#[test]
fn a_font_is_not_chosen_for_characters_only_a_map_it_is_not_shaped_with_has() {
    let font = having_only_maps(
        jetbrains_mono(),
        &[
            (UNICODE_FULL, &CHINESE.map(|written| (written, 'A'))),
            (WINDOWS_FULL_UNICODE, &[('A', 'A')]),
        ],
    );
    let fallbacks = [FontSource::new(font, 0), fallback_with_chinese()];
    let drawn = draw_title(&theme_font(), &fallbacks, CHINESE_TITLE);
    assert_eq!(drawn.report.missing_glyphs, 0);
}

const HEBREW: [char; 3] = ['\u{5d0}', '\u{5d1}', '\u{5d2}'];

/// Texts of several pieces for the failing font, with pieces of the theme's
/// font between them, in either direction and in both at once.
const TEXTS_IN_PIECES: [&str; 6] = [
    CHINESE_TITLE,
    "\u{4f1a} \u{4f1a}",
    "\u{4f1a} report \u{8bae}",
    "\u{5d0}\u{5d1} (\u{5d2}) \u{5d0}",
    "ab \u{4f1a} \u{5d0} \u{5d1}\u{5d2} \u{8bae} cd",
    "\u{5d0} \u{4f1a} ab \u{8bae} \u{5d1}",
];

/// Every glyph is where and what it is without the failed font. A frame
/// shapes most lines more than once, to fit them, which would hide a line
/// that is not whole the first time.
#[test]
fn a_line_shaped_once_is_whole_when_a_font_fails() {
    let characters = [CHINESE.as_slice(), &HEBREW].concat();
    let sound = FontSource::new(having_only(jetbrains_mono(), &characters), 0);
    let failing = having_only(&failing_to_shape(jetbrains_mono()), &characters);
    let failing_first = [FontSource::new(failing, 0), sound.clone()];
    for typed in TEXTS_IN_PIECES {
        for fixture in typed_frames(typed) {
            let expected = fixture.draw_with(&theme_font(), std::slice::from_ref(&sound));
            let drawn = fixture.draw_with(&theme_font(), &failing_first);
            assert_eq!(expected.report.missing_glyphs, 0, "{typed:?}");
            assert_eq!(drawn.report.missing_glyphs, 0, "{typed:?}");
            assert_eq!(drawn.report.unreadable_fallback_fonts, 1);
            assert!(drawn.pixels == expected.pixels, "{typed:?} is not whole");
        }
    }
}

/// Boxes stand for a character only when no font left has it, and each other
/// character is drawn.
#[test]
fn a_line_shaped_once_has_boxes_only_for_what_no_other_font_has() {
    let characters = [CHINESE.as_slice(), &HEBREW].concat();
    let failing = having_only(&failing_to_shape(jetbrains_mono()), &characters);
    let fallbacks = [FontSource::new(failing, 0), fallback_with_chinese()];
    for typed in TEXTS_IN_PIECES {
        // The letter before it, of a script no font here has, is placed and
        // counted before a font fails, and must be counted once.
        let lacking = 1 + typed.chars().filter(|typed| HEBREW.contains(typed)).count();
        for fixture in typed_frames(&format!("\u{1200} {typed}")) {
            let expected = fixture.draw_with(&theme_font(), &fallbacks[1..]);
            let drawn = fixture.draw_with(&theme_font(), &fallbacks);
            assert_eq!(usize::try_from(drawn.report.missing_glyphs), Ok(lacking));
            assert!(drawn.pixels == expected.pixels, "{typed:?} is not whole");
        }
    }
}

#[test]
fn a_line_whose_theme_font_fails_part_way_is_drawn_from_the_fallbacks() {
    let fallbacks = [fallback_with_chinese(), theme_font()];
    for fixture in typed_frames("Ab \u{4f1a} A \u{4f1a} Ac") {
        let expected = fixture.draw_with(&theme_font(), &fallbacks);
        let drawn = fixture.draw_with(&failing_theme_font(), &fallbacks);
        assert_eq!(drawn.report.missing_glyphs, 0);
        assert!(drawn.pixels == expected.pixels, "the line is not whole");
    }
}

/// The font that fails has narrow letters, and the one after it wide ones.
/// The start of a line fits when measured with the first, which fails only
/// once more of the text is tried: what fitted is then measured again.
#[test]
fn a_line_fits_its_width_when_a_font_fails_while_it_is_fitted() {
    let narrow = drawing_only(
        &failing_to_shape(jetbrains_mono()),
        &[(CHINESE[0], 'B'), (CHINESE[1], 'A')],
    );
    let wide = having_only(&with_units_per_em(jetbrains_mono(), 120), &CHINESE);
    let fallbacks = [FontSource::new(narrow, 0), FontSource::new(wide, 0)];
    let long = |length| format!("{}{}", CHINESE[0].to_string().repeat(length), CHINESE[1]);
    // The count of results is fitted as every line is, and its place is told.
    let count = long(18);
    let with_count = |fallbacks: &[FontSource]| {
        let fonts = PanelFonts {
            primary: theme_font(),
            fallbacks,
        };
        FrameFixture::default()
            .with_frame(&thyme_theme(), 1.0, |frame| {
                let frame = PanelFrame {
                    result_count: &count,
                    ..*frame
                };
                PanelRenderer::new().render(&thyme_theme(), &fonts, &frame)
            })
            .expect("the frame draws")
    };
    let expected = with_count(&fallbacks[1..]);
    let drawn = with_count(&fallbacks);
    assert!(expected.report.result_count.left >= expected.report.query_field.left);
    assert_eq!(drawn.report.result_count, expected.report.result_count);
    assert!(drawn.pixels == expected.pixels, "the count is not fitted");
    // A notice that wraps, and one whose last line is cut.
    let notice = long(20);
    let cut = notice.repeat(30);
    for (notices, is_cut) in [(vec![notice], false), (vec![cut], true)] {
        let fixture = FrameFixture {
            notices,
            ..FrameFixture::default()
        };
        let expected = fixture.draw_with(&theme_font(), &fallbacks[1..]);
        let drawn = fixture.draw_with(&theme_font(), &fallbacks);
        assert_eq!(expected.report.notices_cut, is_cut);
        assert!(drawn.pixels == expected.pixels, "a notice is not fitted");
    }
}

#[test]
fn boxes_for_right_to_left_text_stand_in_its_order() {
    let failing = having_only(&failing_to_shape(jetbrains_mono()), &HEBREW);
    let fonts = PanelFonts {
        primary: FontSource::new(failing, 0),
        fallbacks: &[],
    };
    let order = visual_cluster_order(&fonts, "\u{5d0}\u{5d1}\u{5d2}").expect("the font reads");
    assert_eq!(order, vec![4, 2, 0]);
}
