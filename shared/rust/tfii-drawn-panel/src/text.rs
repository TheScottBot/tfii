//! Text: each character's font chosen from the theme's font and the
//! fallbacks, each run shaped with harfrust, and the runs ordered in both
//! directions with unicode-bidi (section 13). No title is drawn as empty
//! boxes while any font supplied has its characters; a glyph no font has is
//! counted as missing rather than hidden.

use std::ops::Range;

use harfrust::Direction;
use unicode_bidi::BidiInfo;

use crate::fonts::FontSet;
use crate::{DrawnPanelError, PanelFonts};

/// One glyph placed on a line, in pixels from the line's start.
#[derive(Clone, Copy, Debug)]
pub(crate) struct PlacedGlyph {
    pub(crate) font_index: usize,
    pub(crate) glyph_id: u16,
    pub(crate) pen_x: f64,
    /// Upwards from the baseline, as fonts measure it.
    pub(crate) rise: f64,
    /// The byte offset in the text of the cluster the glyph draws.
    pub(crate) cluster: usize,
    /// Whether the glyph takes room on the line for a character that is
    /// seen, not a space or a control character: drawn blank, it is missed.
    pub(crate) shows_ink: bool,
}

/// A line of text shaped and ordered for drawing from left to right.
#[derive(Clone, Debug, Default)]
pub(crate) struct ShapedLine {
    pub(crate) glyphs: Vec<PlacedGlyph>,
    pub(crate) width: f64,
    /// Glyphs no font had, each of which draws as the theme font's empty box.
    pub(crate) missing: u32,
}

/// The theme's font is the first of a frame's fonts.
const THEME_FONT_INDEX: usize = 0;

/// The first glyph of every font, drawn for a character it lacks.
const EMPTY_BOX: ttf_parser::GlyphId = ttf_parser::GlyphId(0);

/// The character that ends a line cut short.
const ELLIPSIS: &str = "\u{2026}";

/// Characters that belong to the cluster before them, so they stay in the
/// font of the character they modify when it has them: combining marks,
/// joiners, variation selectors, emoji modifiers and tags. Without them a
/// font that lacks an accent would split a letter from it.
fn continues_cluster(character: char) -> bool {
    matches!(
        u32::from(character),
        0x0300..=0x036f
            | 0x0483..=0x0489
            | 0x0591..=0x05c7
            | 0x0610..=0x061a
            | 0x064b..=0x065f
            | 0x0670
            | 0x06d6..=0x06ed
            | 0x1ab0..=0x1aff
            | 0x1dc0..=0x1dff
            | 0x200c..=0x200d
            | 0x20d0..=0x20ff
            | 0xfe00..=0xfe0f
            | 0xfe20..=0xfe2f
            | 0x1_f3fb..=0x1_f3ff
            | 0xe_0020..=0xe_007f
            | 0xe_0100..=0xe_01ef
    )
}

/// Spaces between words stay in the font around them, so a run of CJK or
/// Arabic is shaped as one run rather than word by word.
fn is_space_between_words(character: char) -> bool {
    matches!(character, ' ' | '\u{a0}' | '\u{3000}')
}

const EMOJI_PRESENTATION_SELECTOR: char = '\u{fe0f}';
const ZERO_WIDTH_JOINER: char = '\u{200d}';

/// Splits a run of one direction into pieces of one font each, in logical
/// order.
fn font_segments(
    fonts: &mut FontSet,
    text: &str,
    direction_run: Range<usize>,
) -> Vec<(Range<usize>, usize)> {
    let mut segments = Vec::new();
    let mut current: Option<(usize, usize)> = None;
    let mut after_joiner = false;
    let run_text = &text[direction_run.clone()];
    let mut characters = run_text.char_indices().peekable();
    while let Some((offset, character)) = characters.next() {
        let position = direction_run.start + offset;
        let next_character = characters.peek().map(|(_, next)| *next);
        let stays =
            after_joiner || continues_cluster(character) || is_space_between_words(character);
        let chosen = match current {
            Some((_, current_font)) if stays && fonts.covers(current_font, character) => {
                current_font
            }
            _ => {
                // An emoji presentation sequence goes to a font with both the
                // base and the selector, so a keycap or a symbol drawn as an
                // emoji is not split from its selector.
                let presentation = (next_character == Some(EMOJI_PRESENTATION_SELECTOR))
                    .then(|| fonts.first_covering_both(character, EMOJI_PRESENTATION_SELECTOR))
                    .flatten();
                presentation
                    .or_else(|| fonts.first_covering(character))
                    .unwrap_or_else(|| current.map_or(0, |(_, current_font)| current_font))
            }
        };
        match current {
            Some((_, current_font)) if current_font == chosen => {}
            Some((start, current_font)) => {
                segments.push((start..position, current_font));
                current = Some((position, chosen));
            }
            None => current = Some((position, chosen)),
        }
        after_joiner = character == ZERO_WIDTH_JOINER;
    }
    if let Some((start, current_font)) = current {
        segments.push((start..direction_run.end, current_font));
    }
    segments
}

/// Shapes a run of one direction onto the end of the line, each piece with
/// its font. When a font fails to shape a piece, what was placed of the run
/// is taken back and all of it is split again among the fonts left, so the
/// run is as it would be without that font.
fn shape_run(
    fonts: &mut FontSet,
    text: &str,
    direction_run: &Range<usize>,
    right_to_left: bool,
    size_pixels: f64,
    line: &mut ShapedLine,
) {
    let (glyphs_before, width_before, missing_before) =
        (line.glyphs.len(), line.width, line.missing);
    fonts.with_settled_fonts(|fonts| {
        line.glyphs.truncate(glyphs_before);
        line.width = width_before;
        line.missing = missing_before;
        let mut segments = font_segments(fonts, text, direction_run.clone());
        if right_to_left {
            segments.reverse();
        }
        for (segment, font_index) in segments {
            // Only the theme's font is chosen once it has failed, for a
            // character no font left has.
            if !fonts.can_shape(font_index) {
                place_empty_boxes(fonts, text, segment, right_to_left, size_pixels, line);
            } else if !shape_segment(
                fonts,
                text,
                segment,
                font_index,
                right_to_left,
                size_pixels,
                line,
            ) {
                return;
            }
        }
    });
}

/// Shapes one piece of one font and direction onto the end of the line, or
/// returns false, the line unchanged, when the font fails to shape it.
fn shape_segment(
    fonts: &mut FontSet,
    text: &str,
    segment: Range<usize>,
    font_index: usize,
    right_to_left: bool,
    size_pixels: f64,
    line: &mut ShapedLine,
) -> bool {
    let direction = if right_to_left {
        Direction::RightToLeft
    } else {
        Direction::LeftToRight
    };
    let Some((shaped, units_per_em)) = fonts.shape(font_index, &text[segment.clone()], direction)
    else {
        return false;
    };
    let pixels_per_unit = size_pixels / f64::from(units_per_em);
    for (information, position) in shaped.glyph_infos().iter().zip(shaped.glyph_positions()) {
        let glyph_id = u16::try_from(information.glyph_id).unwrap_or(0);
        if glyph_id == 0 {
            line.missing += 1;
        }
        let cluster = usize::try_from(information.cluster).unwrap_or(0);
        let shows_ink = position.x_advance > 0
            && text
                .get(segment.start + cluster..)
                .and_then(|rest| rest.chars().next())
                .is_some_and(|character| !character.is_whitespace() && !character.is_control());
        line.glyphs.push(PlacedGlyph {
            font_index,
            glyph_id,
            pen_x: line.width + f64::from(position.x_offset) * pixels_per_unit,
            rise: f64::from(position.y_offset) * pixels_per_unit,
            cluster: segment.start + cluster,
            shows_ink,
        });
        line.width += f64::from(position.x_advance) * pixels_per_unit;
    }
    true
}

/// Characters that are never seen, so no box stands for one: marks of
/// direction and joining, and invisible operators.
fn is_never_seen(character: char) -> bool {
    matches!(
        u32::from(character),
        0xad | 0x200b..=0x200f | 0x202a..=0x202e | 0x2060..=0x206f | 0xfeff
    )
}

/// Stands the theme font's empty box for each character of a piece no font
/// can shape, counted as missing, as for a character no font has.
fn place_empty_boxes(
    fonts: &mut FontSet,
    text: &str,
    segment: Range<usize>,
    right_to_left: bool,
    size_pixels: f64,
    line: &mut ShapedLine,
) {
    let Some(face) = fonts.face(THEME_FONT_INDEX) else {
        return;
    };
    let pixels_per_unit = size_pixels / f64::from(face.units_per_em());
    let advance_of =
        |glyph| f64::from(face.glyph_hor_advance(glyph).unwrap_or(0)) * pixels_per_unit;
    let box_width = advance_of(EMPTY_BOX);
    let space_width = face.glyph_index(' ').map_or(box_width, advance_of);
    let mut seen: Vec<(usize, char)> = text[segment.clone()]
        .char_indices()
        .filter(|(_, character)| !continues_cluster(*character) && !is_never_seen(*character))
        .collect();
    if right_to_left {
        seen.reverse();
    }
    for (offset, character) in seen {
        let shows_ink = !character.is_whitespace() && !character.is_control();
        if shows_ink {
            line.missing += 1;
            line.glyphs.push(PlacedGlyph {
                font_index: THEME_FONT_INDEX,
                glyph_id: EMPTY_BOX.0,
                pen_x: line.width,
                rise: 0.0,
                cluster: segment.start + offset,
                shows_ink,
            });
        }
        line.width += if shows_ink { box_width } else { space_width };
    }
}

/// Whether text written as typed runs from right to left: its first strong
/// letter is right to left, as `shape_line` orders its paragraph.
pub(crate) fn runs_right_to_left(first: &str, then: &str) -> bool {
    let direction = match unicode_bidi::get_base_direction(first) {
        unicode_bidi::Direction::Mixed => unicode_bidi::get_base_direction(then),
        known => known,
    };
    direction == unicode_bidi::Direction::Rtl
}

/// Shapes a line of text at a size in pixels, ordered for drawing from left
/// to right: each paragraph's runs in visual order, and within a right to
/// left run its pieces from last to first.
pub(crate) fn shape_line(fonts: &mut FontSet, text: &str, size_pixels: f64) -> ShapedLine {
    let mut line = ShapedLine::default();
    if text.is_empty() {
        return line;
    }
    let bidi = BidiInfo::new(text, None);
    for paragraph in &bidi.paragraphs {
        let (levels, runs) = bidi.visual_runs(paragraph, paragraph.range.clone());
        for direction_run in runs {
            let right_to_left = levels
                .get(direction_run.start)
                .is_some_and(unicode_bidi::Level::is_rtl);
            shape_run(
                fonts,
                text,
                &direction_run,
                right_to_left,
                size_pixels,
                &mut line,
            );
        }
    }
    line
}

/// The first number of characters tried when looking for the longest
/// start of a text that fits: a line rarely holds fewer.
const FIRST_TRY_CHARACTERS: usize = 16;

/// The largest count from `minimum` to `count` for which `fits` holds,
/// where `fits` holds for every count below one for which it holds. Counts
/// are tried doubling from a short one, then halved between the last that
/// fitted and the first that did not, so the cost follows the length that
/// fits, not the length of the text: a title of four thousand bytes in a
/// line holding fifty characters is shaped in pieces of at most about a
/// hundred.
fn largest_fitting(
    minimum: usize,
    count: usize,
    mut fits: impl FnMut(usize) -> bool,
) -> Option<usize> {
    if count < minimum {
        return None;
    }
    let mut known_fit = None;
    let mut tried = FIRST_TRY_CHARACTERS.clamp(minimum, count);
    while fits(tried) {
        known_fit = Some(tried);
        if tried == count {
            return known_fit;
        }
        tried = tried.saturating_mul(2).min(count);
    }
    let first_failing = tried;
    let mut lower = known_fit.map_or(minimum, |fitting| fitting + 1);
    let mut upper = first_failing;
    while lower < upper {
        let middle = lower + (upper - lower) / 2;
        if fits(middle) {
            known_fit = Some(middle);
            lower = middle + 1;
        } else {
            upper = middle;
        }
    }
    known_fit
}

/// The byte offset after each of the first `characters` characters.
fn end_of_characters(text: &str, characters: usize) -> usize {
    text.char_indices()
        .nth(characters)
        .map_or(text.len(), |(offset, _)| offset)
}

/// Shapes a line to fit a width: the whole text if it fits, otherwise the
/// longest start of it that fits with an ellipsis after it, or nothing when
/// not even the ellipsis fits. Also says whether text was left out. When a
/// font fails part way, starts measured with it are measured again.
pub(crate) fn shape_line_to_fit(
    fonts: &mut FontSet,
    text: &str,
    size_pixels: f64,
    maximum_width: f64,
) -> (ShapedLine, bool) {
    fonts
        .with_settled_fonts(|fonts| shape_line_to_fit_once(fonts, text, size_pixels, maximum_width))
}

fn shape_line_to_fit_once(
    fonts: &mut FontSet,
    text: &str,
    size_pixels: f64,
    maximum_width: f64,
) -> (ShapedLine, bool) {
    let character_count = text.chars().count();
    let candidate = |fonts: &mut FontSet, kept_characters: usize| {
        if kept_characters == character_count {
            return shape_line(fonts, text, size_pixels);
        }
        let end = end_of_characters(text, kept_characters);
        let kept = format!("{}{ELLIPSIS}", text[..end].trim_end());
        shape_line(fonts, &kept, size_pixels)
    };
    let fitting = largest_fitting(0, character_count, |kept_characters| {
        candidate(fonts, kept_characters).width <= maximum_width
    });
    match fitting {
        Some(kept_characters) => (
            candidate(fonts, kept_characters),
            kept_characters < character_count,
        ),
        None => (ShapedLine::default(), !text.is_empty()),
    }
}

/// Shapes the longest start of `text` that fits the width with an
/// ellipsis after it, even when the whole text would fit: the line before
/// text that is left out.
fn shape_line_ending_in_ellipsis(
    fonts: &mut FontSet,
    text: &str,
    size_pixels: f64,
    maximum_width: f64,
) -> ShapedLine {
    let character_count = text.chars().count();
    let candidate = |fonts: &mut FontSet, kept_characters: usize| {
        let end = end_of_characters(text, kept_characters);
        let kept = format!("{}{ELLIPSIS}", text[..end].trim_end());
        shape_line(fonts, &kept, size_pixels)
    };
    largest_fitting(0, character_count, |kept_characters| {
        candidate(fonts, kept_characters).width <= maximum_width
    })
    .map_or_else(ShapedLine::default, |kept_characters| {
        candidate(fonts, kept_characters)
    })
}

/// Breaks text into lines that each fit the width, at spaces where it can
/// and within a word where a word alone is wider, up to `maximum_lines`.
/// Returns the lines and whether text was left over, in which case the last
/// line ends in an ellipsis. With `more_follows`, text after this text is
/// left out, so the last line allowed ends in an ellipsis even when this
/// text fits.
pub(crate) fn wrap_lines(
    fonts: &mut FontSet,
    text: &str,
    size_pixels: f64,
    maximum_width: f64,
    (maximum_lines, more_follows): (usize, bool),
) -> (Vec<ShapedLine>, bool) {
    let mut lines = Vec::new();
    let mut remaining = text.trim_start();
    while !remaining.is_empty() {
        if lines.len() + 1 == maximum_lines {
            if more_follows {
                let last = fonts.with_settled_fonts(|fonts| {
                    shape_line_ending_in_ellipsis(fonts, remaining, size_pixels, maximum_width)
                });
                lines.push(last);
                return (lines, true);
            }
            let (last, cut) = shape_line_to_fit(fonts, remaining, size_pixels, maximum_width);
            lines.push(last);
            return (lines, cut);
        }
        if lines.len() == maximum_lines {
            return (lines, true);
        }
        let (end, line) = fonts.with_settled_fonts(|fonts| {
            let end = longest_fitting_start(fonts, remaining, size_pixels, maximum_width);
            let line = shape_line(fonts, remaining[..end].trim_end(), size_pixels);
            (end, line)
        });
        lines.push(line);
        remaining = remaining[end..].trim_start();
    }
    (lines, false)
}

/// The byte length of the longest start of `text` that fits the width,
/// ending at a space if one fits, and at least one character so every line
/// makes progress.
fn longest_fitting_start(fonts: &mut FontSet, text: &str, size_pixels: f64, width: f64) -> usize {
    let character_count = text.chars().count();
    let fitting_characters = largest_fitting(1, character_count, |characters| {
        let end = end_of_characters(text, characters);
        shape_line(fonts, &text[..end], size_pixels).width <= width
    })
    .unwrap_or(1);
    let fitting = end_of_characters(text, fitting_characters);
    if fitting == text.len() {
        return fitting;
    }
    text[..fitting]
        .char_indices()
        .rev()
        .find(|(offset, character)| *offset > 0 && is_space_between_words(*character))
        .map_or(fitting, |(offset, space)| offset + space.len_utf8())
}

/// The byte offset of each cluster of `text`, in the order the clusters are
/// drawn from left to right, for tests of direction.
///
/// # Errors
///
/// [`DrawnPanelError::PrimaryFontUnreadable`] when the theme's font cannot
/// be read, and [`DrawnPanelError::TooManyFallbackFonts`] past that bound.
pub fn visual_cluster_order(fonts: &PanelFonts, text: &str) -> Result<Vec<usize>, DrawnPanelError> {
    let mut font_set = FontSet::new(fonts)?;
    let line = shape_line(&mut font_set, text, 16.0);
    let mut order: Vec<usize> = Vec::new();
    for glyph in line.glyphs {
        if order.last() != Some(&glyph.cluster) {
            order.push(glyph.cluster);
        }
    }
    Ok(order)
}
