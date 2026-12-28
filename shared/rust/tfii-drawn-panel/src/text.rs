//! Text: each character's font chosen from the theme's font and the
//! fallbacks, each run shaped with harfrust, and the runs ordered in both
//! directions with unicode-bidi (section 13). A character is drawn by the
//! first font supplied that has a glyph for it of which something is seen.
//! What shaping then makes of the glyphs is the font's own affair. A
//! character no font can draw is an empty box counted as missing.

use std::collections::HashSet;
use std::ops::Range;

use harfrust::{Direction, GlyphId};
use unicode_bidi::{BidiClass, BidiInfo, bidi_class};

use crate::characters::{continues_cluster, is_seen, is_space_between_words};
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
    /// Whether the glyph is the font's own for a character that is seen:
    /// drawn blank, it is counted as undrawable.
    pub(crate) should_be_seen: bool,
}

/// A line of text shaped and ordered for drawing from left to right.
#[derive(Clone, Debug, Default)]
pub(crate) struct ShapedLine {
    pub(crate) glyphs: Vec<PlacedGlyph>,
    pub(crate) width: f64,
    /// Characters no font could draw, each an empty box.
    pub(crate) missing: u32,
}

/// The theme's font is the first of a frame's fonts.
const THEME_FONT_INDEX: usize = 0;

/// The first glyph of every font, drawn for a character it lacks.
const EMPTY_BOX: u16 = 0;

/// What a mark with no letter stands on.
const DOTTED_CIRCLE: char = '\u{25cc}';

/// The character that ends a line cut short.
const ELLIPSIS: &str = "\u{2026}";

const EMOJI_PRESENTATION_SELECTOR: char = '\u{fe0f}';
const ZERO_WIDTH_JOINER: char = '\u{200d}';

/// Characters beside one another that one font draws, or that no font has
/// anything to draw with.
struct Segment {
    range: Range<usize>,
    /// `None` for empty boxes.
    font_index: Option<usize>,
}

/// Whether the character stands on the one before it.
fn is_mark(character: char) -> bool {
    bidi_class(character) == BidiClass::NSM
}

/// The first font, the theme's then each fallback in order, that draws the
/// character, and `also` too if one is given.
fn first_drawing(fonts: &mut FontSet, character: char, also: Option<char>) -> Option<usize> {
    (0..fonts.count()).find(|font_index| {
        fonts.covers(*font_index, character)
            && also.is_none_or(|also| fonts.covers(*font_index, also))
    })
}

/// Splits a run of one direction into segments of one font each, in logical
/// order.
fn font_segments(fonts: &mut FontSet, text: &str, direction_run: Range<usize>) -> Vec<Segment> {
    let mut segments: Vec<Segment> = Vec::new();
    let mut after_joiner = false;
    let mut after_circle = false;
    let run_text = &text[direction_run.clone()];
    let mut characters = run_text.char_indices().peekable();
    while let Some((offset, character)) = characters.next() {
        let start = direction_run.start + offset;
        let end = start + character.len_utf8();
        let next_character = characters.peek().map(|(_, next)| *next);
        let current = segments.last().and_then(|segment| segment.font_index);
        let stays =
            after_joiner || continues_cluster(character) || is_space_between_words(character);
        let stays = stays || (after_circle && is_mark(character));
        let font_index = match current {
            Some(current_font) if stays && fonts.covers(current_font, character) => {
                Some(current_font)
            }
            _ => {
                // An emoji presentation sequence goes to a font with both the
                // base and the selector, so a keycap or a symbol drawn as an
                // emoji is not split from its selector. A dotted circle goes
                // to a font with the mark on it too, which knows its place.
                let with_next = next_character.filter(|next| {
                    *next == EMOJI_PRESENTATION_SELECTOR
                        || (character == DOTTED_CIRCLE && is_mark(*next))
                });
                with_next
                    .and_then(|_| first_drawing(fonts, character, with_next))
                    .or_else(|| first_drawing(fonts, character, None))
                    .or_else(|| {
                        // Shaping may still draw a letter from its parts, or
                        // gives the font's own box. A glyph the font has and
                        // that shows nothing would be neither.
                        let font_index = current.unwrap_or(THEME_FONT_INDEX);
                        (fonts.can_shape(font_index)
                            && fonts.glyph_of(font_index, character).is_none())
                        .then_some(font_index)
                    })
            }
        };
        match segments.last_mut() {
            Some(segment) if segment.font_index == font_index => segment.range.end = end,
            _ => segments.push(Segment {
                range: start..end,
                font_index,
            }),
        }
        after_joiner = character == ZERO_WIDTH_JOINER;
        after_circle = character == DOTTED_CIRCLE;
    }
    segments
}

/// Shapes a run of one direction onto the end of the line, each segment with
/// its font. When a font fails to shape a segment, what was placed of the run
/// is taken back and all of it is split again among the fonts left, so the
/// run is as it would be without that font there. A font fails once a frame
/// at most, so this ends.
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
    loop {
        line.glyphs.truncate(glyphs_before);
        line.width = width_before;
        line.missing = missing_before;
        let mut segments = font_segments(fonts, text, direction_run.clone());
        if right_to_left {
            segments.reverse();
        }
        let all_are_shaped = segments.into_iter().all(|Segment { range, font_index }| {
            let piece = Piece {
                text,
                range,
                right_to_left,
                size_pixels,
            };
            let Some(font_index) = font_index else {
                piece.place_empty_boxes(fonts, line);
                return true;
            };
            piece.shape(fonts, font_index, line)
        });
        if all_are_shaped {
            return;
        }
    }
}

/// A piece of a text, of one direction.
struct Piece<'text> {
    text: &'text str,
    range: Range<usize>,
    right_to_left: bool,
    size_pixels: f64,
}

impl Piece<'_> {
    /// Shapes the piece with a font onto the end of the line, or returns
    /// false, the line unchanged, when the font fails to shape it. A blank
    /// glyph that shaping puts in the place of one that shows something is
    /// what the font means, as for the characters of a ligature.
    fn shape(&self, fonts: &mut FontSet, font_index: usize, line: &mut ShapedLine) -> bool {
        let direction = if self.right_to_left {
            Direction::RightToLeft
        } else {
            Direction::LeftToRight
        };
        let piece_text = &self.text[self.range.clone()];
        let Some(shaped) = fonts.shape(font_index, piece_text, direction) else {
            return false;
        };
        let should_be_seen: HashSet<u32> = piece_text
            .chars()
            .filter(|character| is_seen(*character))
            .filter_map(|character| fonts.glyph_of(font_index, character))
            .collect();
        let pixels_per_unit = self.size_pixels / f64::from(shaped.units_per_em);
        let positions = shaped.glyphs.glyph_positions();
        for (information, position) in shaped.glyphs.glyph_infos().iter().zip(positions) {
            let glyph_id = u16::try_from(information.glyph_id).unwrap_or(EMPTY_BOX);
            if glyph_id == EMPTY_BOX {
                line.missing += 1;
            }
            line.glyphs.push(PlacedGlyph {
                font_index,
                glyph_id,
                pen_x: line.width + f64::from(position.x_offset) * pixels_per_unit,
                rise: f64::from(position.y_offset) * pixels_per_unit,
                cluster: self.range.start + usize::try_from(information.cluster).unwrap_or(0),
                should_be_seen: should_be_seen.contains(&information.glyph_id),
            });
            line.width += f64::from(position.x_advance) * pixels_per_unit;
        }
        fonts.take_back(shaped);
        true
    }

    /// Stands the theme font's empty box for each character of the piece that
    /// should be seen, counted as missing. A mark shares the box of the
    /// character before it.
    fn place_empty_boxes(&self, fonts: &mut FontSet, line: &mut ShapedLine) {
        let Some(font) = fonts.font(THEME_FONT_INDEX) else {
            return;
        };
        let pixels_per_unit = self.size_pixels / f64::from(font.units_per_em());
        let advances = font.glyph_metrics();
        let advance_of = |glyph| f64::from(advances.h_advance(glyph)) * pixels_per_unit;
        let box_width = advance_of(GlyphId::from(EMPTY_BOX));
        let space_width = font
            .charmap()
            .map_unicode(' ')
            .map_or(box_width, advance_of);
        let mut standing: Vec<(usize, char)> = self.text[self.range.clone()]
            .char_indices()
            .filter(|(offset, character)| {
                character.is_whitespace()
                    || character.is_control()
                    || (is_seen(*character) && (*offset == 0 || !continues_cluster(*character)))
            })
            .collect();
        if self.right_to_left {
            standing.reverse();
        }
        for (offset, character) in standing {
            if is_seen(character) {
                line.missing += 1;
                line.glyphs.push(PlacedGlyph {
                    font_index: THEME_FONT_INDEX,
                    glyph_id: EMPTY_BOX,
                    pen_x: line.width,
                    rise: 0.0,
                    cluster: self.range.start + offset,
                    should_be_seen: false,
                });
                line.width += box_width;
            } else {
                line.width += space_width;
            }
        }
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
/// left run its pieces from last to first. A mark that starts the text has no
/// letter to stand on, and alone would lie outside the line, so it stands on
/// a dotted circle.
pub(crate) fn shape_line(fonts: &mut FontSet, text: &str, size_pixels: f64) -> ShapedLine {
    let mut line = ShapedLine::default();
    let Some(first) = text.chars().next() else {
        return line;
    };
    if is_seen(first) && is_mark(first) {
        let on_a_circle = format!("{DOTTED_CIRCLE}{text}");
        line = shape_line(fonts, &on_a_circle, size_pixels);
        for glyph in &mut line.glyphs {
            glyph.cluster = glyph.cluster.saturating_sub(DOTTED_CIRCLE.len_utf8());
        }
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
