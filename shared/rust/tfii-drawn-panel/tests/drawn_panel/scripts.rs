//! Text in any script (section 13, WE14): Latin, Cyrillic, combining accents,
//! CJK, emoji and Arabic titles each draw with no missing glyph boxes, from
//! the theme's font and the system's fallback fonts; and text runs in both
//! directions.
//!
//! The fallback fonts are the platform's own, which may not be
//! redistributed, so the test that draws with them reads them where macOS
//! keeps them: the fonts CoreText's cascade list for the theme's font names
//! for these scripts on macOS 27.2.1. Windows' fallback fonts come through
//! DirectWrite, and are WE15's to test. The planted case, the same titles
//! with no fallback fonts counted as missing, runs on every host.

use tfii_drawn_panel::{
    FontSource, PanelFonts, PanelRenderer, RenderedFrame, face_index_for_postscript_name,
    visual_cluster_order,
};

use crate::support::{FrameFixture, jetbrains_mono, pixel_at, row, thyme_theme, vendored_fonts};

/// A title in each script WE14 names.
const SCRIPT_TITLES: [(&str, &str); 6] = [
    ("Latin", "Quarterly report, final"),
    ("Cyrillic", "Квартальный отчёт"),
    (
        "combining accents",
        "Cafe\u{301} me\u{301}lange, A\u{30a}se",
    ),
    ("CJK", "会议记录 草稿 会議の議事録"),
    (
        "emoji",
        "Launch \u{1f680} notes \u{1f469}\u{1f3fd}\u{200d}\u{1f4bb} \u{2705}",
    ),
    ("Arabic", "تقرير الربع السنوي"),
];

/// Scripts the theme's font carries itself.
const SCRIPTS_IN_THE_THEME_FONT: [&str; 3] = ["Latin", "Cyrillic", "combining accents"];

fn one_row_frame(title: &str) -> FrameFixture {
    FrameFixture {
        query: "report".to_owned(),
        rows: vec![row(title, &["Window", "Preview"], None)],
        ..FrameFixture::default()
    }
}

/// How many pixels of a row's title area differ from the same frame with an
/// empty title: the ink the title put down. Used with the system's fallback
/// fonts, so on macOS only.
#[cfg(target_os = "macos")]
fn title_ink_pixels(
    theme: &tfii_drawn_panel::PanelTheme,
    fonts: &PanelFonts,
    title: &str,
    scale: f64,
) -> usize {
    let mut renderer = PanelRenderer::new();
    let with_title = one_row_frame(title)
        .draw(&mut renderer, theme, fonts, scale)
        .expect("a one row frame draws");
    let without_title = one_row_frame("")
        .draw(&mut renderer, theme, fonts, scale)
        .expect("a one row frame draws");
    with_title
        .pixels
        .as_chunks::<4>()
        .0
        .iter()
        .zip(without_title.pixels.as_chunks::<4>().0)
        .filter(|(drawn, empty)| drawn != empty)
        .count()
}

#[cfg(target_os = "macos")]
fn macos_fallback_font_bytes() -> Vec<(Vec<u8>, &'static str)> {
    [
        (
            "/System/Library/Fonts/Hiragino Sans GB.ttc",
            "HiraginoSansGB-W3",
        ),
        ("/System/Library/Fonts/GeezaPro.ttc", "GeezaPro"),
        (
            "/System/Library/Fonts/Apple Color Emoji.ttc",
            "AppleColorEmoji",
        ),
    ]
    .into_iter()
    .map(|(font_path, postscript_name)| {
        let bytes = std::fs::read(font_path).unwrap_or_else(|read_error| {
            panic!("macOS keeps the fallback font {font_path}, but: {read_error}")
        });
        (bytes, postscript_name)
    })
    .collect()
}

#[cfg(target_os = "macos")]
fn macos_fallback_sources<'font>(
    fallback_bytes: &'font [(Vec<u8>, &'static str)],
) -> Vec<FontSource<'font>> {
    fallback_bytes
        .iter()
        .map(|(bytes, postscript_name)| FontSource {
            bytes,
            face_index: face_index_for_postscript_name(bytes, postscript_name)
                .unwrap_or_else(|| panic!("no face named {postscript_name}")),
        })
        .collect()
}

#[cfg(target_os = "macos")]
#[test]
fn each_script_draws_with_no_missing_glyph_boxes_from_the_theme_font_and_the_system_fallbacks() {
    let fallback_bytes = macos_fallback_font_bytes();
    let fallbacks = macos_fallback_sources(&fallback_bytes);
    let fonts = PanelFonts {
        primary: vendored_fonts().primary,
        fallbacks: &fallbacks,
    };
    let theme = thyme_theme();
    for (script, title) in SCRIPT_TITLES {
        let drawn_frame = one_row_frame(title)
            .draw(&mut PanelRenderer::new(), &theme, &fonts, 2.0)
            .unwrap_or_else(|refusal| panic!("the {script} title was refused: {refusal}"));
        assert_eq!(
            drawn_frame.report.missing_glyphs, 0,
            "the {script} title drew empty boxes"
        );
        assert_eq!(
            drawn_frame.report.undrawable_glyphs, 0,
            "the {script} title had glyphs that could not be drawn"
        );
        assert_eq!(drawn_frame.report.unreadable_fallback_fonts, 0);
        let ink = title_ink_pixels(&theme, &fonts, title, 1.0);
        assert!(ink > 40, "the {script} title drew only {ink} pixels");
    }
}

#[test]
fn without_fallback_fonts_cjk_emoji_and_arabic_titles_are_counted_as_missing() {
    let theme = thyme_theme();
    for (script, title) in SCRIPT_TITLES {
        let drawn_frame = one_row_frame(title)
            .draw(&mut PanelRenderer::new(), &theme, &vendored_fonts(), 1.0)
            .unwrap_or_else(|refusal| panic!("the {script} title was refused: {refusal}"));
        if SCRIPTS_IN_THE_THEME_FONT.contains(&script) {
            assert_eq!(
                drawn_frame.report.missing_glyphs, 0,
                "JetBrains Mono lacks part of the {script} title"
            );
        } else {
            assert!(
                drawn_frame.report.missing_glyphs > 0,
                "the {script} title reported nothing missing with no font for it"
            );
        }
    }
}

/// The line the panels show for a browser tab's neighbours (section 7), each
/// arrow after the panels' left-to-right mark, or after nothing.
fn neighbours_line(mark: &str, left: &str, right: &str) -> String {
    format!("{mark}← {left} · {mark}→ {right}")
}

const LEFT_TO_RIGHT_MARK: &str = "\u{200e}";
const HEBREW_LEFT: &str = "\u{5d0}\u{5d1}\u{5d2}";
const HEBREW_RIGHT: &str = "\u{5e9}\u{5ea}";

/// Draws a browser tab's row with the marks and without them: nothing is
/// missing, and the two frames are the same to the pixel.
fn check_marks_are_not_seen(fonts: &PanelFonts, left: &str, right: &str) {
    let [marked, unmarked] = [LEFT_TO_RIGHT_MARK, ""].map(|mark| {
        let mut fixture = one_row_frame("Inbox");
        fixture.rows[0].neighbours = neighbours_line(mark, left, right);
        fixture
            .draw(&mut PanelRenderer::new(), &thyme_theme(), fonts, 1.0)
            .expect("a one row frame draws")
    });
    assert_eq!(marked.report.missing_glyphs, 0);
    assert_eq!(marked.report.undrawable_glyphs, 0);
    assert!(marked.pixels == unmarked.pixels, "a mark was drawn");
}

#[test]
fn a_browser_tabs_line_draws_from_the_theme_font_alone_and_its_marks_are_not_seen() {
    check_marks_are_not_seen(&vendored_fonts(), "Dra…", "Sent");
}

#[cfg(target_os = "macos")]
#[test]
fn the_marks_are_not_seen_when_a_system_fallback_font_could_draw_them() {
    let fallback_bytes = macos_fallback_font_bytes();
    let fonts = PanelFonts {
        primary: vendored_fonts().primary,
        fallbacks: &macos_fallback_sources(&fallback_bytes),
    };
    check_marks_are_not_seen(&fonts, "Dra…", "会议 Sent");
}

/// Whether the parts of a line are drawn from left to right in the order
/// given, whichever way each part's letters run.
fn parts_stand_in_order(line: &str, parts: &[&str]) -> bool {
    let order = visual_cluster_order(&vendored_fonts(), line).expect("the vendored font reads");
    parts
        .iter()
        .map(|part| {
            let start = line.rfind(part).expect("the line holds the part");
            let places = order
                .iter()
                .enumerate()
                .filter(|(_, cluster)| (start..start + part.len()).contains(*cluster))
                .map(|(place, _)| place);
            (places.clone().min(), places.max())
        })
        .is_sorted_by(|earlier, later| earlier.1 < later.0)
}

#[test]
fn neighbours_stand_left_and_right_whichever_way_their_titles_run() {
    let stand = |mark: &str, left: &str, right: &str| {
        parts_stand_in_order(
            &neighbours_line(mark, left, right),
            &["←", left, "→", right],
        )
    };
    for (left, right) in [
        (HEBREW_LEFT, HEBREW_RIGHT),
        (HEBREW_LEFT, "Sent"),
        ("Drafts", HEBREW_RIGHT),
        ("Drafts", "Sent"),
    ] {
        assert!(
            stand(LEFT_TO_RIGHT_MARK, left, right),
            "{left:?} then {right:?}"
        );
    }
    // The line begins with an arrow, which has no direction, so without the
    // marks a right to left title gives the whole line its direction.
    for (left, right) in [(HEBREW_LEFT, HEBREW_RIGHT), (HEBREW_LEFT, "Sent")] {
        assert!(!stand("", left, right), "{left:?} then {right:?}");
    }
}

#[test]
fn a_lone_right_to_left_neighbour_stands_after_its_arrow() {
    for arrow in ["←", "→"] {
        let stands = |mark: &str| {
            parts_stand_in_order(
                &format!("{mark}{arrow} {HEBREW_LEFT}"),
                &[arrow, HEBREW_LEFT],
            )
        };
        assert!(stands(LEFT_TO_RIGHT_MARK), "{arrow}");
        assert!(!stands(""), "{arrow} without a mark");
    }
}

#[test]
fn a_fallback_font_that_is_not_a_font_is_skipped_and_counted() {
    let not_a_font = b"not a font at all".to_vec();
    let fallbacks = [FontSource {
        bytes: &not_a_font,
        face_index: 0,
    }];
    let fonts = PanelFonts {
        primary: vendored_fonts().primary,
        fallbacks: &fallbacks,
    };
    let drawn_frame = one_row_frame("会議")
        .draw(&mut PanelRenderer::new(), &thyme_theme(), &fonts, 1.0)
        .expect("a frame with an unreadable fallback still draws");
    assert_eq!(drawn_frame.report.unreadable_fallback_fonts, 1);
    assert!(drawn_frame.report.missing_glyphs > 0);
}

/// A collection whose header claims 2^32 - 1 faces in a few bytes is not
/// a font, and reading it panics nowhere, in any build: not found by name,
/// skipped and counted as a fallback, refused as the theme's font.
#[test]
fn a_font_collection_claiming_more_faces_than_it_holds_is_not_read() {
    let mut lying = b"ttcf\x00\x01\x00\x00\xff\xff\xff\xff".to_vec();
    lying.extend([0; 64]);
    assert_eq!(face_index_for_postscript_name(&lying, "AnyName"), None);
    let lying_face = FontSource {
        bytes: &lying,
        face_index: 3,
    };
    let theme_font = vendored_fonts().primary;
    let mut renderer = PanelRenderer::new();
    let frame = one_row_frame("\u{4f1a}\u{8b70}");
    let with_lying_fallback = PanelFonts {
        primary: theme_font,
        fallbacks: std::slice::from_ref(&lying_face),
    };
    let unreadable = frame
        .draw(&mut renderer, &thyme_theme(), &with_lying_fallback, 1.0)
        .map(|drawn| drawn.report.unreadable_fallback_fonts);
    assert_eq!(unreadable.ok(), Some(1));
    let refusal = frame
        .draw(
            &mut renderer,
            &thyme_theme(),
            &PanelFonts {
                primary: lying_face,
                fallbacks: &[],
            },
            1.0,
        )
        .err();
    assert!(refusal.is_some(), "a lying collection is no theme font");
}

#[test]
fn right_to_left_text_is_ordered_right_to_left_within_left_to_right_text() {
    // "abc " then Hebrew alef, bet, gimel, two bytes each from offset 4.
    let order = visual_cluster_order(&vendored_fonts(), "abc \u{5d0}\u{5d1}\u{5d2}")
        .expect("the vendored font reads");
    assert_eq!(order, vec![0, 1, 2, 3, 8, 6, 4]);
}

#[test]
fn an_arabic_word_reads_from_right_to_left() {
    let order = visual_cluster_order(&vendored_fonts(), "تقرير").expect("the vendored font reads");
    assert_eq!(order, vec![8, 6, 4, 2, 0]);
}

#[test]
fn a_combining_accent_joins_the_letter_before_it_in_one_cluster() {
    let order =
        visual_cluster_order(&vendored_fonts(), "Cafe\u{301}").expect("the vendored font reads");
    assert_eq!(order, vec![0, 1, 2, 3]);
}

#[test]
fn a_face_is_found_by_its_postscript_name_and_an_unknown_name_or_non_font_is_not() {
    assert_eq!(
        face_index_for_postscript_name(jetbrains_mono(), "JetBrainsMono-Regular"),
        Some(0)
    );
    assert_eq!(
        face_index_for_postscript_name(b"not a font", "JetBrainsMono-Regular"),
        None
    );
}

#[cfg(target_os = "macos")]
#[test]
fn a_face_within_a_collection_is_found_by_its_postscript_name() {
    let collection = std::fs::read("/System/Library/Fonts/Hiragino Sans GB.ttc")
        .expect("macOS keeps Hiragino Sans GB");
    assert_eq!(
        face_index_for_postscript_name(&collection, "HiraginoSansGB-W6"),
        Some(2)
    );
    assert_eq!(
        face_index_for_postscript_name(&collection, "NoSuchFace"),
        None
    );
}

/// CoreText names a font it falls back to by a named instance of a variable
/// face, such as the CJK fallback's `-Thin`, whose PostScript name is in the
/// face's `fvar` table rather than its own name record. The face holding the
/// instance is the one found.
#[cfg(target_os = "macos")]
#[test]
fn a_face_within_a_collection_is_found_by_a_named_instances_postscript_name() {
    let collection = std::fs::read("/System/Library/Fonts/CJKSymbolsFallback.ttc")
        .expect("macOS keeps the CJK symbols fallback");
    let regular = face_index_for_postscript_name(&collection, ".CJKSymbolsFallbackSC-Regular")
        .expect("the face's own name is found");
    assert_eq!(
        face_index_for_postscript_name(&collection, ".CJKSymbolsFallbackSC-Thin"),
        Some(regular)
    );
    assert_eq!(
        face_index_for_postscript_name(&collection, ".CJKSymbolsFallbackSC-Nonexistent"),
        None
    );
}

/// `Apple Color Emoji` has no image for some emoji in the strike nearest a
/// size, such as 40 and 52 pixels for the melting face: the nearest strike
/// that has one is scaled instead, at every size Thyme draws them at 200%,
/// so none is drawn blank.
#[cfg(target_os = "macos")]
#[test]
fn colour_emoji_missing_from_the_nearest_strike_are_drawn_from_another() {
    let fallback_bytes = macos_fallback_font_bytes();
    let fallbacks = macos_fallback_sources(&fallback_bytes);
    let fonts = PanelFonts {
        primary: vendored_fonts().primary,
        fallbacks: &fallbacks,
    };
    let theme = thyme_theme();
    let title = "A\u{1fae0}B\u{1f9fe}C\u{1fabf}D\u{1f46a}E\u{1f600}F";
    for scale in [1.0, 2.0] {
        let drawn_frame = one_row_frame(title)
            .draw(&mut PanelRenderer::new(), &theme, &fonts, scale)
            .expect("the emoji title draws");
        assert_eq!(drawn_frame.report.missing_glyphs, 0, "at {scale}x");
        assert_eq!(drawn_frame.report.undrawable_glyphs, 0, "at {scale}x");
        for emoji in [
            '\u{1fae0}',
            '\u{1f9fe}',
            '\u{1fabf}',
            '\u{1f46a}',
            '\u{1f600}',
        ] {
            let ink = title_ink_pixels(&theme, &fonts, &emoji.to_string(), scale);
            assert!(
                ink > 100,
                "U+{:X} drew only {ink} pixels at {scale}x",
                u32::from(emoji)
            );
        }
    }
}

/// The caret stands at the logical end of what is typed: after the last
/// letter of a left to right query, at its right; before the last letter
/// of a right to left one, at its left, where the next letter will go.
/// The query's first strong letter sets its direction, as the field's does.
#[test]
fn the_caret_stands_at_the_logical_end_of_the_query_in_either_direction() {
    let caret_offset = |query: &str, marked_text: &str| {
        let drawn_frame = FrameFixture {
            query: query.to_owned(),
            marked_text: marked_text.to_owned(),
            ..one_row_frame("Quarterly report")
        }
        .draw(
            &mut PanelRenderer::new(),
            &thyme_theme(),
            &vendored_fonts(),
            1.0,
        )
        .expect("the frame draws");
        drawn_frame.report.caret.left - drawn_frame.report.query_field.left
    };
    let hebrew = "\u{5e9}\u{5dc}\u{5d5}\u{5dd}";
    for (query, marked_text) in [
        ("report", ""),
        ("abc \u{5e9}\u{5dc}\u{5d5}\u{5dd}", ""),
        ("re", "po"),
    ] {
        let offset = caret_offset(query, marked_text);
        assert!(
            offset > 20.0,
            "{query:?} put the caret {offset} from the left"
        );
    }
    for (query, marked_text) in [
        (hebrew, ""),
        ("\u{5e9}\u{5dc}\u{5d5}\u{5dd} abc", ""),
        ("\u{5e9}\u{5dc}", "\u{5d5}\u{5dd}"),
        ("\u{62a}\u{642}\u{631}\u{64a}\u{631}", ""),
    ] {
        let offset = caret_offset(query, marked_text);
        assert!(
            offset < 1.0,
            "{query:?} put the caret {offset} from the left"
        );
    }
}

/// The query field drawn with its three parts: the typed text before the
/// marked text, the marked text, and the typed text after it.
fn query_field_drawn(before: &str, marked_text: &str, after: &str) -> RenderedFrame {
    FrameFixture {
        query: before.to_owned(),
        marked_text: marked_text.to_owned(),
        query_after_marked: after.to_owned(),
        ..one_row_frame("Quarterly report")
    }
    .draw(
        &mut PanelRenderer::new(),
        &thyme_theme(),
        &vendored_fonts(),
        1.0,
    )
    .expect("the frame draws")
}

/// A pixel position within the frame, which the fixture keeps small and
/// non-negative.
fn whole_pixels(value: f64) -> u32 {
    assert!(
        (0.0..=f64::from(u16::MAX)).contains(&value),
        "{value} is off the frame"
    );
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "checked non-negative and within u16 just above"
    )]
    let pixels = value as u32;
    pixels
}

/// The query field's pixels from `from_left` to its right edge, row by row.
fn query_field_pixels_from(drawn_frame: &RenderedFrame, from_left: f64) -> Vec<u8> {
    let field = drawn_frame.report.query_field;
    let columns = whole_pixels(from_left.ceil())..whole_pixels((field.left + field.width).floor());
    let mut pixels = Vec::new();
    for row_index in
        whole_pixels(field.top.floor())..whole_pixels((field.top + field.height).ceil())
    {
        for column in columns.clone() {
            pixels.extend_from_slice(&pixel_at(drawn_frame, column, row_index));
        }
    }
    pixels
}

/// Reconverting a word within the query: the caret, and so the input
/// method's candidate window, stands at the end of the marked text, not at
/// the end of the query; the typed text after the marked text is drawn
/// after it, not underlined.
#[test]
fn a_reconverted_word_within_the_query_has_the_caret_and_only_its_own_underline() {
    let reconverting = query_field_drawn("abc ", "def", " ghi");
    let at_the_end = query_field_drawn("abc ", "def", "");
    assert_eq!(
        reconverting.report.caret, at_the_end.report.caret,
        "the caret stands at the end of the marked text"
    );
    let typed_after = query_field_drawn("abc def", "", " ghi");
    let underlined_after = query_field_drawn("abc ", "def ghi", "");
    let after_caret = reconverting.report.caret.left + reconverting.report.caret.width;
    assert!(
        query_field_pixels_from(&reconverting, after_caret)
            == query_field_pixels_from(&typed_after, after_caret),
        "the text after the marked text is drawn as typed text"
    );
    assert!(
        query_field_pixels_from(&reconverting, after_caret)
            != query_field_pixels_from(&underlined_after, after_caret),
        "the text after the marked text is not underlined"
    );

    // Right to left, the marked text's logical end is its left edge, with
    // the text after it further left.
    let right_to_left = query_field_drawn("\u{5e9}\u{5dc} ", "\u{5d5}\u{5dd}", " \u{5d0}\u{5d1}");
    let right_to_left_at_the_end = query_field_drawn("\u{5e9}\u{5dc} ", "\u{5d5}\u{5dd}", "");
    assert!(
        right_to_left.report.caret.left > right_to_left_at_the_end.report.caret.left + 10.0,
        "the caret stands right of the text after the marked text"
    );
}
