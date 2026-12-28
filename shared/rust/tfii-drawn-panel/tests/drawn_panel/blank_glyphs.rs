//! A font that has a character and cannot draw it: `PingFang` on macOS 27
//! has outlines no reader here draws, and a font may lack one glyph's. The
//! character goes to the first font that can draw it, or is an empty box
//! counted as missing. It is never blank with nothing said.

use std::collections::HashMap;

use harfrust::Font;
use tfii_drawn_panel::{FontSource, PanelFonts, PanelRenderer, RenderedFrame};

use crate::altered_fonts::{
    GlyphImageFile, collection, drawing_a_google_image, drawing_blank, drawing_images,
    drawing_only, glyph_of, having_only, joining, with_a_damaged_outline,
    with_a_line_for_an_outline, with_an_enormous_outline, without_outlines, without_table,
};
use crate::support::{draw_one_title, draw_one_title_with, jetbrains_mono, pixel_at};

const CHINESE: [char; 2] = ['\u{4f1a}', '\u{8bae}'];
const CHINESE_TITLE: &str = "\u{4f1a}\u{8bae} \u{4f1a}";

fn theme_font() -> FontSource {
    FontSource::new(jetbrains_mono(), 0)
}

fn owned(font: Vec<u8>) -> FontSource {
    FontSource::new(font, 0)
}

/// A frame with a title of 14 pixels.
fn draw_title(primary: &FontSource, fallbacks: &[FontSource], title: &str) -> RenderedFrame {
    let fonts = PanelFonts {
        primary: primary.clone(),
        fallbacks,
    };
    draw_one_title(&fonts, 14.0, title)
}

#[track_caller]
fn check_whole(drawn: &RenderedFrame, expected: &RenderedFrame) {
    assert_eq!(drawn.report.missing_glyphs, 0);
    assert_eq!(drawn.report.undrawable_glyphs, 0);
    assert!(drawn.pixels == expected.pixels, "the text was not drawn");
}

#[test]
fn a_fallback_font_with_no_outlines_is_passed_over_for_the_next() {
    let sound = having_only(jetbrains_mono(), &CHINESE);
    // As many as the system's list may name before one that draws.
    let mut fallbacks = vec![owned(without_outlines(&sound)); 20];
    fallbacks.push(owned(sound));
    let expected = draw_title(&theme_font(), &fallbacks[20..], CHINESE_TITLE);
    let drawn = draw_title(&theme_font(), &fallbacks, CHINESE_TITLE);
    check_whole(&drawn, &expected);
    // It was read, and shapes: it only cannot draw.
    assert_eq!(drawn.report.unreadable_fallback_fonts, 0);
}

#[test]
fn text_only_a_font_with_no_outlines_has_is_boxes_counted_as_missing() {
    let outlineless = without_outlines(&having_only(jetbrains_mono(), &CHINESE));
    let expected = draw_title(&theme_font(), &[], CHINESE_TITLE);
    let drawn = draw_title(&theme_font(), &[owned(outlineless)], CHINESE_TITLE);
    assert_eq!(drawn.report.missing_glyphs, 3);
    assert!(drawn.pixels == expected.pixels, "the boxes were not drawn");
}

#[test]
fn text_of_a_theme_font_with_no_outlines_is_drawn_from_a_fallback() {
    let outlineless = owned(without_outlines(jetbrains_mono()));
    let title = "Report, final 2026";
    let expected = draw_title(&theme_font(), &[], title);
    let drawn = draw_title(&outlineless, &[theme_font()], title);
    check_whole(&drawn, &expected);
    let alone = draw_title(&outlineless, &[], title);
    assert!(alone.report.missing_glyphs >= 16, "{:?}", alone.report);
}

/// Fonts whose glyph of the letter A cannot be drawn: it is blank, or its
/// outline cannot be read or covers nothing.
fn fonts_that_cannot_draw_the_letter_a() -> [Vec<u8>; 4] {
    let font = jetbrains_mono();
    [
        drawing_blank(font, &['A']),
        with_a_damaged_outline(font, 'A'),
        with_a_line_for_an_outline(font, 'A', [500, 0]),
        with_a_line_for_an_outline(font, 'A', [0, 500]),
    ]
}

#[test]
fn one_character_the_theme_font_cannot_draw_is_drawn_from_a_fallback() {
    let title = "BAB A, CABAAC";
    let expected = draw_title(&theme_font(), &[], title);
    for font in fonts_that_cannot_draw_the_letter_a() {
        let drawn = draw_title(&owned(font), &[theme_font()], title);
        check_whole(&drawn, &expected);
    }
}

#[test]
fn one_character_a_fallback_font_cannot_draw_is_drawn_from_the_next() {
    let expected = draw_title(
        &theme_font(),
        &[owned(having_only(jetbrains_mono(), &CHINESE))],
        CHINESE_TITLE,
    );
    for font in fonts_that_cannot_draw_the_letter_a() {
        // Both characters are drawn as the letter A.
        let fallbacks = [
            owned(having_only(&font, &CHINESE)),
            owned(having_only(jetbrains_mono(), &CHINESE)),
        ];
        let drawn = draw_title(&theme_font(), &fallbacks, CHINESE_TITLE);
        check_whole(&drawn, &expected);
    }
}

/// The box stands where the letter would, as wide as any letter here, and
/// the letters beside it are drawn.
#[test]
fn a_character_no_font_can_draw_is_a_box_counted_as_missing() {
    let expected = draw_title(&theme_font(), &[], "B\u{4f1a}C \u{4f1a}");
    assert_eq!(expected.report.missing_glyphs, 2);
    for font in fonts_that_cannot_draw_the_letter_a() {
        let other = owned(font.clone());
        for fallbacks in [&[][..], &[other][..]] {
            let drawn = draw_title(&owned(font.clone()), fallbacks, "BAC A");
            assert_eq!(drawn.report.missing_glyphs, 2);
            assert_eq!(drawn.report.undrawable_glyphs, 0);
            assert!(drawn.pixels == expected.pixels, "no box was drawn");
        }
    }
}

/// Right to left text is taken again from its own characters too.
#[test]
fn right_to_left_text_a_font_cannot_draw_is_drawn_from_the_next() {
    let hebrew = ['\u{5d0}', '\u{5d1}', '\u{5d2}'];
    let drawn_as = [(hebrew[0], 'B'), (hebrew[1], 'A'), (hebrew[2], 'C')];
    let title = "\u{5d0}\u{5d1}\u{5d2} (\u{5d1}) \u{5d2}";
    let sound = owned(drawing_only(jetbrains_mono(), &drawn_as));
    let expected = draw_title(&theme_font(), std::slice::from_ref(&sound), title);
    for font in fonts_that_cannot_draw_the_letter_a() {
        let fallbacks = [owned(drawing_only(&font, &drawn_as)), sound.clone()];
        check_whole(&draw_title(&theme_font(), &fallbacks, title), &expected);
    }
}

/// A font may mean to draw nothing for characters it has, once they are
/// shaped: no other font is asked for them, and nothing is counted.
#[test]
fn a_blank_glyph_put_in_place_by_shaping_is_what_the_font_means() {
    let joined = owned(joining(jetbrains_mono(), &['f', 'i'], ' '));
    let drawn = draw_title(&joined, &[theme_font()], "fit of fins");
    check_whole(&drawn, &draw_title(&joined, &[], "fit of fins"));
    let expected = draw_title(&theme_font(), &[], " t of  ns");
    assert!(drawn.pixels == expected.pixels);
}

/// A glyph that cannot be read is not one the font means to be blank.
#[test]
fn an_unreadable_glyph_put_in_place_by_shaping_is_counted() {
    let damaged = with_a_damaged_outline(jetbrains_mono(), 'Z');
    let drawn = draw_title(&owned(joining(&damaged, &['A'], 'Z')), &[], "BAC");
    assert_eq!(drawn.report.missing_glyphs, 0);
    assert_eq!(drawn.report.undrawable_glyphs, 1);
}

/// Every ligature of `JetBrains Mono`, as the text that is written for it,
/// from the names of the font's own glyphs: `less_equal_greater.liga`.
fn ligatures_of_the_theme_font() -> Vec<String> {
    let font = Font::new(jetbrains_mono(), 0).expect("the font reads");
    let written: HashMap<_, _> = ('!'..='~')
        .filter_map(|character| Some((font.charmap().map_unicode(character)?, character)))
        .collect();
    let character_of = |name: &str| written.get(&font.glyph_by_name(name)?).copied();
    font.glyph_names()
        .filter_map(|(_, name)| {
            let joined = name.as_str().strip_suffix(".liga")?;
            joined.split('_').map(character_of).collect()
        })
        .collect()
}

/// `JetBrains Mono` draws most ligatures as one wide glyph on the last
/// character, over a blank one for each before it, and some have a gap where
/// a blank one stands. The blank ones are not missing, and no other font is
/// asked to draw them.
#[test]
fn every_ligature_of_the_theme_font_stays_whole() {
    let unjoined = owned(without_table(jetbrains_mono(), *b"GSUB"));
    let ligatures = ligatures_of_the_theme_font();
    assert_eq!(ligatures.len(), 153);
    let (mut broken, mut as_separate) = (Vec::new(), Vec::new());
    for joined in &ligatures {
        let title = format!("a{joined}b {joined}");
        let whole = draw_title(&theme_font(), &[], &title);
        let beside_a_fallback = draw_title(&theme_font(), &[theme_font()], &title);
        let parts = draw_title(&unjoined, &[], &title);
        if whole.report.missing_glyphs + whole.report.undrawable_glyphs > 0
            || beside_a_fallback.pixels != whole.pixels
        {
            broken.push(joined);
        }
        if whole.pixels == parts.pixels {
            as_separate.push(joined);
        }
    }
    assert!(broken.is_empty(), "{broken:?}");
    // These the font only moves by less than is seen.
    assert_eq!(as_separate, ["/\\", "\\/", "|||"]);
}

/// The base is drawn and the mark cannot be: the letter stands, and the mark
/// is counted.
#[test]
fn a_mark_its_font_draws_blank_is_counted() {
    let blank_mark = drawing_blank(jetbrains_mono(), &['\u{301}']);
    let drawn = draw_title(&owned(blank_mark), &[], "x\u{301}y");
    assert_eq!(drawn.report.missing_glyphs, 0);
    assert_eq!(drawn.report.undrawable_glyphs, 1);
    let unmarked = draw_title(&theme_font(), &[], "xy");
    assert!(drawn.pixels == unmarked.pixels);
}

/// That an outline both across and up covers nothing is found only as it is
/// drawn.
#[test]
fn a_glyph_with_a_line_for_an_outline_is_counted() {
    let flat = with_a_line_for_an_outline(jetbrains_mono(), 'A', [500, 500]);
    let drawn = draw_title(&owned(flat), &[], "BAB");
    assert_eq!(drawn.report.missing_glyphs, 0);
    assert_eq!(drawn.report.undrawable_glyphs, 1);
}

/// An outline of more lines than the bound is not drawn, and is counted.
#[test]
fn a_glyph_with_an_enormous_outline_is_counted() {
    let enormous = with_an_enormous_outline(jetbrains_mono(), 'A');
    let drawn = draw_title(&owned(enormous), &[], "BAB");
    assert_eq!(drawn.report.missing_glyphs, 0);
    assert_eq!(drawn.report.undrawable_glyphs, 1);
}

#[test]
fn characters_that_show_nothing_are_not_missed() {
    let unseen = [
        ' ',
        '\u{a0}',
        '\u{2003}',
        '\u{3000}',
        '\u{ad}',
        '\u{34f}',
        '\u{61c}',
        '\u{115f}',
        '\u{180e}',
        '\u{200b}',
        '\u{200e}',
        '\u{2028}',
        '\u{2060}',
        '\u{2800}',
        '\u{3164}',
        '\u{fe0f}',
        '\u{feff}',
        '\u{ffa0}',
        '\u{e0001}',
        '\u{e0100}',
        '\u{11d45}',
        '\u{11d97}',
    ];
    let drawn_as: Vec<_> = unseen.map(|character| (character, ' ')).to_vec();
    let fallback = owned(drawing_only(jetbrains_mono(), &drawn_as));
    for character in unseen {
        let drawn = draw_title(
            &theme_font(),
            std::slice::from_ref(&fallback),
            &format!("a{character}b"),
        );
        let code = u32::from(character);
        assert_eq!(drawn.report.missing_glyphs, 0, "U+{code:04X}");
        assert_eq!(drawn.report.undrawable_glyphs, 0, "U+{code:04X}");
    }
}

/// A font without an accented letter that has the letter and the accent
/// draws the two, when no other font has it whole.
#[test]
fn a_letter_a_font_has_only_in_parts_is_drawn_from_them() {
    let parts = owned(drawing_only(
        jetbrains_mono(),
        &[
            ('0', '0'),
            ('1', '1'),
            ('7', '7'),
            ('e', 'e'),
            ('\u{301}', '\u{301}'),
        ],
    ));
    let drawn = draw_title(&parts, &[], "\u{e9}");
    let expected = draw_title(&parts, &[], "e\u{301}");
    assert!(drawn.pixels == expected.pixels);
    assert_eq!(
        drawn.report.missing_glyphs,
        draw_title(&parts, &[], "e").report.missing_glyphs
    );
}

/// The characters of a cluster, and the spaces between words, go to one font
/// and are shaped together, though another font before it has the later ones.
#[test]
fn a_cluster_stays_in_one_font() {
    let joined = joining(jetbrains_mono(), &['A', 'C'], 'Z');
    let joined_three = joining(jetbrains_mono(), &['A', 'C', 'B'], 'Z');
    for (font, title) in [
        // A hand with a tone of skin, a flag with a tag, and a mark.
        (&joined, "\u{1f44b}\u{1f3fd}"),
        (&joined, "\u{1f3f4}\u{e0067}"),
        (&joined, "\u{4f1a}\u{20dd}"),
        // The space of Chinese and Japanese.
        (&joined, "\u{4f1a}\u{3000}"),
        (&joined_three, "\u{1f469}\u{200d}\u{1f4bb}"),
    ] {
        let drawn_as: Vec<_> = title.chars().zip(['A', 'C', 'B']).collect();
        let whole = owned(drawing_only(font, &drawn_as));
        let later = owned(drawing_only(jetbrains_mono(), &drawn_as[1..]));
        let expected = draw_title(&theme_font(), &[], "Z");
        let drawn = draw_title(&theme_font(), &[later, whole], title);
        check_whole(&drawn, &expected);
    }
}

/// A symbol written to be drawn as an emoji goes to a font with both, before
/// one with the symbol alone.
#[test]
fn a_symbol_with_the_emoji_selector_goes_to_a_font_with_both() {
    let symbol = '\u{2764}';
    let plain = owned(drawing_only(jetbrains_mono(), &[(symbol, 'A')]));
    let both = [(symbol, 'B'), ('\u{fe0f}', ' ')];
    let emoji = owned(drawing_only(jetbrains_mono(), &both));
    let fallbacks = [plain, emoji];
    for (title, letter) in [("\u{2764}\u{fe0f}", "B"), ("\u{2764}", "A")] {
        let drawn = draw_title(&theme_font(), &fallbacks, title);
        check_whole(&drawn, &draw_title(&theme_font(), &[], letter));
    }
}

/// A mark with no letter before it is drawn on a dotted circle, whichever
/// fonts have the two.
#[test]
fn a_mark_that_starts_a_text_stands_on_a_dotted_circle() {
    let expected = draw_title(&theme_font(), &[], "\u{25cc}\u{301}x");
    check_whole(&draw_title(&theme_font(), &[], "\u{301}x"), &expected);
    // A mark of Thai, in a font with no circle.
    let thai = [owned(drawing_only(
        jetbrains_mono(),
        &[('\u{e34}', '\u{301}')],
    ))];
    let drawn = draw_title(&theme_font(), &thai, "\u{e34}x");
    let expected = draw_title(&theme_font(), &thai, "\u{25cc}\u{e34}x");
    let unmarked = draw_title(&theme_font(), &thai, "\u{25cc}x");
    check_whole(&drawn, &expected);
    assert!(drawn.pixels != unmarked.pixels);
}

/// A font for a script may place its marks on its own circle, or, given a
/// mark with nothing before it, add a second.
#[test]
fn a_dotted_circle_and_its_mark_go_to_a_font_with_both() {
    let mark = '\u{e34}';
    let drawn_as = [('\u{25cc}', 'A'), (mark, 'C')];
    let both = owned(drawing_only(
        &joining(jetbrains_mono(), &['A', 'C'], 'Z'),
        &drawn_as,
    ));
    let mark_alone = owned(drawing_only(jetbrains_mono(), &drawn_as[1..]));
    let expected = draw_title(&theme_font(), &[], "Z");
    for title in ["\u{e34}", "\u{25cc}\u{e34}"] {
        let fallbacks = [mark_alone.clone(), both.clone()];
        check_whole(&draw_title(&theme_font(), &fallbacks, title), &expected);
    }
}

/// Faces of one file are told apart from one frame to the next.
#[test]
fn another_face_of_the_same_file_is_drawn_from_its_own_glyphs() {
    let font = jetbrains_mono();
    let other = with_a_line_for_an_outline(font, 'A', [500, 500]);
    let file = FontSource::new(collection(&[font, &other]), 0);
    let mut renderer = PanelRenderer::new();
    let undrawable = [0, 1, 0].map(|face_index| {
        let primary = FontSource {
            face_index,
            ..file.clone()
        };
        let fonts = PanelFonts {
            primary,
            fallbacks: &[],
        };
        let frame = draw_one_title_with(&mut renderer, &fonts, 14.0, "BAB");
        frame.report.undrawable_glyphs
    });
    assert_eq!(undrawable, [0, 1, 0]);
}

const BLUE: [u8; 4] = [0, 0, 255, 255];
const RED: [u8; 4] = [255, 0, 0, 255];
const CLEAR: [u8; 4] = [0, 0, 0, 0];

/// A square PNG file of one colour, red, green, blue and alpha.
fn square_image(side: u32, colour: [u8; 4]) -> Vec<u8> {
    let mut file = Vec::new();
    let mut encoder = png::Encoder::new(&mut file, side, side);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().expect("written to memory");
    let pixels = colour.repeat(usize::try_from(side * side).expect("small"));
    writer.write_image_data(&pixels).expect("written to memory");
    drop(writer);
    file
}

fn image_of_the_letter_a(file: &[u8]) -> [GlyphImageFile<'_>; 1] {
    [GlyphImageFile {
        character: 'A',
        corner: [0, 0],
        kind: *b"png ",
        file,
    }]
}

/// A frame of the first Chinese character, drawn from images of the letter A
/// in the strikes given.
fn draw_from_images(strikes: &[(u16, &[u8])], after: &[FontSource]) -> RenderedFrame {
    let images: Vec<_> = strikes
        .iter()
        .map(|(size, file)| (*size, image_of_the_letter_a(file)))
        .collect();
    let strikes: Vec<_> = images
        .iter()
        .map(|(size, image)| (*size, image.as_slice()))
        .collect();
    let font = having_only(&drawing_images(jetbrains_mono(), &strikes), &CHINESE);
    let fallbacks = [&[owned(font)], after].concat();
    draw_title(&theme_font(), &fallbacks, "\u{4f1a}")
}

/// The first and last column and row of the pixels of one colour.
fn place_of(frame: &RenderedFrame, [red, green, blue, alpha]: [u8; 4]) -> Option<[u32; 4]> {
    let size = frame.report.size;
    let places: Vec<_> = (0..size.height_pixels)
        .flat_map(|row| (0..size.width_pixels).map(move |column| (column, row)))
        .filter(|(column, row)| pixel_at(frame, *column, *row) == [blue, green, red, alpha])
        .collect();
    let columns = places.iter().map(|place| place.0);
    let rows = places.iter().map(|place| place.1);
    Some([
        columns.clone().min()?,
        columns.max()?,
        rows.clone().min()?,
        rows.max()?,
    ])
}

/// The image is scaled by the title's size, 14 pixels, over its strike's,
/// and its bottom left corner stands where the font puts it.
#[test]
fn an_image_is_drawn_at_its_place_and_its_size() {
    let image = square_image(28, BLUE);
    let place_drawn_by = |font: &[u8]| {
        let fallbacks = [owned(having_only(font, &CHINESE))];
        let frame = draw_title(&theme_font(), &fallbacks, "\u{4f1a}");
        assert_eq!(frame.report.undrawable_glyphs, 0);
        assert_eq!(frame.report.missing_glyphs, 0);
        (place_of(&frame, BLUE).expect("the image is drawn"), frame)
    };
    let image_at = |corner| {
        let [mut placed] = image_of_the_letter_a(&image);
        placed.corner = corner;
        placed
    };
    let place = |corner| {
        let images = [image_at(corner)];
        place_drawn_by(&drawing_images(jetbrains_mono(), &[(28, &images)]))
    };
    let ([left, right, top, bottom], frame) = place([0, 0]);
    assert_eq!([right - left + 1, bottom - top + 1], [14, 14]);
    let geometry = frame.report.row_geometry(&[], 0);
    assert!((f64::from(left) - geometry.text_left).abs() < 1.0);
    assert!((f64::from(bottom) + 1.0 - geometry.baselines.title).abs() < 1.0);
    // Four pixels of the strike to the right and six up are two and three.
    let (moved, _) = place([4, 6]);
    assert_eq!(moved, [left + 2, right + 2, top - 3, bottom - 3]);
    // Where a font gives the place of the image's top, it is 28 further up.
    let top_left = image_at([4, 6 + 28]);
    let google = drawing_a_google_image(jetbrains_mono(), 28, 28, &top_left);
    assert_eq!(place_drawn_by(&google).0, moved);
}

/// The strike a little larger than needed is scaled down, before one larger
/// still, and before a smaller one.
#[test]
fn the_image_nearest_above_the_size_is_drawn() {
    let [blue, red] = [square_image(16, BLUE), square_image(16, RED)];
    for strikes in [
        [(16, &*blue), (64, &*red), (10, &*red)],
        [(10, &*red), (64, &*red), (16, &*blue)],
    ] {
        let frame = draw_from_images(&strikes, &[]);
        assert!(place_of(&frame, BLUE).is_some());
        assert_eq!(place_of(&frame, RED), None);
    }
}

/// An image past the bound on its side is not decoded: a strike whose image
/// is within it is drawn, or the next font.
#[test]
fn an_image_too_large_to_decode_is_passed_over() {
    let [large, small] = [square_image(513, RED), square_image(16, BLUE)];
    let frame = draw_from_images(&[(16, &large), (10, &small)], &[]);
    assert!(place_of(&frame, BLUE).is_some());
    let next = [owned(having_only(jetbrains_mono(), &CHINESE))];
    let frame = draw_from_images(&[(16, &large)], &next);
    let expected = draw_title(&theme_font(), &next, "\u{4f1a}");
    check_whole(&frame, &expected);
    let alone = draw_from_images(&[(16, &large)], &[]);
    assert_eq!(alone.report.missing_glyphs, 1);
}

/// Whether an image can be decoded, and shows anything, is found only as it
/// is drawn.
#[test]
fn an_image_that_shows_nothing_is_counted() {
    let mut damaged = square_image(16, BLUE);
    let header_bytes = 33;
    damaged.truncate(header_bytes + 12);
    for file in [damaged, square_image(16, CLEAR)] {
        let frame = draw_from_images(&[(16, &file)], &[]);
        assert_eq!(frame.report.missing_glyphs, 0);
        assert_eq!(frame.report.undrawable_glyphs, 1);
    }
}

/// An image whose left half is red and right half blue.
fn two_coloured_image() -> Vec<u8> {
    let mut file = Vec::new();
    let mut encoder = png::Encoder::new(&mut file, 28, 28);
    encoder.set_color(png::ColorType::Rgba);
    let mut writer = encoder.write_header().expect("written to memory");
    let row = [RED.repeat(14), BLUE.repeat(14)].concat();
    writer
        .write_image_data(&row.repeat(28))
        .expect("written to memory");
    drop(writer);
    file
}

/// A frame of a character drawn as the letter B, whose record in the strike
/// is of the kind given, beside an image for the letter A.
fn draw_from_a_record(kind: [u8; 4], record: &[u8]) -> RenderedFrame {
    let image = two_coloured_image();
    let [own] = image_of_the_letter_a(&image);
    let other = GlyphImageFile {
        character: 'B',
        corner: [0, 0],
        kind,
        file: record,
    };
    let font = drawing_images(jetbrains_mono(), &[(28, &[own, other])]);
    // Each font has its own images within a file of several.
    let drawn = drawing_only(&font, &[(CHINESE[0], 'B')]);
    let fallback = FontSource::new(collection(&[jetbrains_mono(), &drawn]), 1);
    draw_title(&theme_font(), &[fallback], "\u{4f1a}")
}

/// `Apple Color Emoji` has the emoji that face right as mirror images.
#[test]
fn a_glyph_that_mirrors_another_is_drawn_mirrored() {
    let image = two_coloured_image();
    let straight = draw_from_a_record(*b"png ", &image);
    let mirrored = draw_from_a_record(*b"flip", &glyph_of(jetbrains_mono(), 'A').to_be_bytes());
    assert_eq!(mirrored.report.missing_glyphs, 0);
    assert_eq!(mirrored.report.undrawable_glyphs, 0);
    let places = |frame, colours: [_; 2]| colours.map(|colour| place_of(frame, colour));
    assert!(place_of(&straight, RED).is_some());
    assert_eq!(
        places(&mirrored, [RED, BLUE]),
        places(&straight, [BLUE, RED])
    );
}

/// The mirror image of a mirror image is not looked for, so none can go
/// round, and a record cut short or of a type not known is no image.
#[test]
fn a_record_that_is_no_image_is_a_box() {
    let itself = glyph_of(jetbrains_mono(), 'B').to_be_bytes();
    let nothing = glyph_of(jetbrains_mono(), 'C').to_be_bytes();
    let mirrored = glyph_of(jetbrains_mono(), 'A').to_be_bytes();
    for (kind, record) in [
        (*b"flip", &itself[..]),
        (*b"flip", &nothing),
        (*b"flip", &itself[..1]),
        (*b"flip", &[0xff, 0xff]),
        (*b"tiff", b"II*"),
        (*b"tiff", &mirrored),
    ] {
        let frame = draw_from_a_record(kind, record);
        assert_eq!(frame.report.missing_glyphs, 1, "{kind:?}");
    }
}

/// Shaping puts a glyph in place whose record is of a type not known: it is
/// counted, as it is not blank by intention.
#[test]
fn an_unknown_record_put_in_place_by_shaping_is_counted() {
    let image = two_coloured_image();
    let [own] = image_of_the_letter_a(&image);
    let other = GlyphImageFile {
        character: 'B',
        corner: [0, 0],
        kind: *b"tiff",
        file: b"II*",
    };
    let images = drawing_images(jetbrains_mono(), &[(28, &[own, other])]);
    let joined = joining(&images, &['A'], 'B');
    let fallback = owned(having_only(&joined, &CHINESE));
    let frame = draw_title(&theme_font(), &[fallback], "\u{4f1a}");
    assert_eq!(frame.report.missing_glyphs, 0);
    assert_eq!(frame.report.undrawable_glyphs, 1);
}
