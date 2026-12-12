//! Independent probes of the interrobang's legibility at every size from 8 to
//! 256 (test-T19), not only the golden sizes. The shape itself is approved;
//! these check that its three properties survive every size, measured from
//! the pixels alone rather than from the crate's own geometry ranges:
//!
//! - the exclamation mark's bar shows above the question mark's hook;
//! - the hook's left side stays open: no closed counter left of the bar;
//! - the dot stands apart from the rest of the glyph.
//!
//! The icon is drawn with the glyph in pure red on a black tile and a blue
//! outline, so the red byte of the premultiplied buffer is the glyph's
//! coverage and nothing else.

use std::collections::VecDeque;

use tfii_tray_icon::{
    BYTES_PER_PIXEL, MAXIMUM_TRAY_ICON_PIXELS, MINIMUM_TRAY_ICON_PIXELS, ThemeColour,
    TrayIconColours, TrayIconSize, TrayIconState, render_tray_icon,
};

const RED_ON_BLACK: TrayIconColours = TrayIconColours {
    panel_fill: ThemeColour::new(0, 0, 0),
    outline_colour: ThemeColour::new(0, 0, 255),
    primary_text: ThemeColour::new(255, 0, 0),
};

/// A pixel at least half covered by the glyph reads as ink.
const INK_THRESHOLD: u8 = 128;

/// The glyph's coverage, one byte a pixel, top row first.
struct GlyphCoverage {
    side: usize,
    coverage: Vec<u8>,
}

impl GlyphCoverage {
    fn for_size(size_pixels: u32) -> Self {
        let size = TrayIconSize::new(size_pixels).expect("in range");
        let image = render_tray_icon(size, &RED_ON_BLACK, TrayIconState::Active);
        let coverage = image
            .pixels()
            .as_chunks::<BYTES_PER_PIXEL>()
            .0
            .iter()
            .map(|pixel| pixel[2])
            .collect();
        Self {
            side: usize::try_from(size_pixels).expect("small"),
            coverage,
        }
    }

    fn at(&self, column: usize, row: usize) -> u8 {
        self.coverage[row * self.side + column]
    }

    fn row_columns(&self, row: usize, threshold: u8) -> Vec<usize> {
        (0..self.side)
            .filter(|column| self.at(*column, row) >= threshold)
            .collect()
    }

    /// The first row with any glyph at all.
    fn top_row(&self) -> usize {
        (0..self.side)
            .find(|row| !self.row_columns(*row, 1).is_empty())
            .expect("the glyph is drawn")
    }

    /// The bar's columns, read from the glyph's top row: a contiguous run.
    fn bar_columns(&self) -> (usize, usize) {
        let columns = self.row_columns(self.top_row(), 1);
        let first = columns[0];
        let last = *columns.last().expect("not empty");
        assert_eq!(
            columns.len(),
            last - first + 1,
            "{}: the top row of the glyph is not one run: {columns:?}",
            self.side
        );
        (first, last + 1)
    }

    /// Labels connected regions of pixels for which `belongs` holds; eight
    /// neighbours when `diagonal`, four otherwise.
    fn regions(&self, belongs: impl Fn(u8) -> bool, diagonal: bool) -> Vec<Option<usize>> {
        let mut labels = vec![None; self.side * self.side];
        let mut next_label = 0;
        let side = isize::try_from(self.side).expect("small");
        let mut steps = vec![(0, 1), (1, 0), (0, -1), (-1, 0)];
        if diagonal {
            steps.extend([(1, 1), (1, -1), (-1, 1), (-1, -1)]);
        }
        for start in 0..self.side * self.side {
            if labels[start].is_some() || !belongs(self.coverage[start]) {
                continue;
            }
            labels[start] = Some(next_label);
            let mut queue = VecDeque::from([start]);
            while let Some(index) = queue.pop_front() {
                let column = isize::try_from(index % self.side).expect("small");
                let row = isize::try_from(index / self.side).expect("small");
                for (step_column, step_row) in &steps {
                    let (next_column, next_row) = (column + step_column, row + step_row);
                    if next_column < 0 || next_row < 0 || next_column >= side || next_row >= side {
                        continue;
                    }
                    let neighbour = usize::try_from(next_row * side + next_column).expect("in");
                    if labels[neighbour].is_none() && belongs(self.coverage[neighbour]) {
                        labels[neighbour] = Some(next_label);
                        queue.push_back(neighbour);
                    }
                }
            }
            next_label += 1;
        }
        labels
    }
}

fn every_size() -> impl Iterator<Item = u32> {
    MINIMUM_TRAY_ICON_PIXELS..=MAXIMUM_TRAY_ICON_PIXELS
}

fn assert_no_failures(failures: &[String]) {
    assert!(
        failures.is_empty(),
        "{} sizes fail:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

#[test]
fn at_every_size_the_bar_shows_whole_pixels_above_the_hook_and_runs_through_it() {
    let mut failures = Vec::new();
    for size_pixels in every_size() {
        let glyph = GlyphCoverage::for_size(size_pixels);
        let top_row = glyph.top_row();
        let (bar_start, bar_end) = glyph.bar_columns();
        // Rows at the top where the glyph is the bar alone, fully covered
        // and with nothing beside it.
        let bar_alone_rows = (top_row..glyph.side)
            .take_while(|row| {
                glyph.row_columns(*row, 1) == (bar_start..bar_end).collect::<Vec<_>>()
                    && (bar_start..bar_end).all(|column| glyph.at(column, *row) == 255)
            })
            .count();
        let hook_row = top_row + bar_alone_rows;
        let hook_reaches_both_sides = {
            let columns = glyph.row_columns(hook_row, 1);
            columns.iter().any(|column| *column < bar_start)
                || columns.iter().any(|column| *column >= bar_end)
        };
        if bar_alone_rows == 0 || !hook_reaches_both_sides {
            failures.push(format!(
                "{size_pixels}: {bar_alone_rows} rows of bar alone above the hook, \
                 hook seen at row {hook_row}: {hook_reaches_both_sides}"
            ));
        }
        // The bar is centred: its margins differ by at most a pixel.
        let left_margin = bar_start;
        let right_margin = glyph.side - bar_end;
        if left_margin.abs_diff(right_margin) > 1 {
            failures.push(format!(
                "{size_pixels}: bar margins {left_margin} and {right_margin}"
            ));
        }
    }
    assert_no_failures(&failures);
}

#[test]
fn at_every_size_no_closed_counter_forms_left_of_the_bar() {
    let mut failures = Vec::new();
    for size_pixels in every_size() {
        let glyph = GlyphCoverage::for_size(size_pixels);
        let (bar_start, _) = glyph.bar_columns();
        // Background is everything less than half covered, joined only
        // through edges, so a diagonal pinch of ink counts as closing.
        let background = glyph.regions(|coverage| coverage < INK_THRESHOLD, false);
        let outside_label = background[0].expect("the corner is background");
        let mut enclosed = Vec::new();
        for row in 0..glyph.side {
            for column in 0..bar_start {
                let label = background[row * glyph.side + column];
                if label.is_some() && label != Some(outside_label) {
                    enclosed.push((column, row));
                }
            }
        }
        if !enclosed.is_empty() {
            failures.push(format!(
                "{size_pixels}: background left of the bar is enclosed at {:?}",
                &enclosed[..enclosed.len().min(6)]
            ));
        }
        // And there is a counter to keep open: some row has ink left of the
        // bar, then background, then the bar.
        let has_open_counter = (0..glyph.side).any(|row| {
            bar_start >= 2
                && glyph.at(bar_start - 1, row) < INK_THRESHOLD
                && glyph.at(bar_start, row) >= INK_THRESHOLD
                && (0..bar_start - 1).any(|column| glyph.at(column, row) >= INK_THRESHOLD)
        });
        if !has_open_counter {
            failures.push(format!(
                "{size_pixels}: no row shows the hook's left arm apart from the bar"
            ));
        }
    }
    assert_no_failures(&failures);
}

/// Fails at 8 pixels: the hook's bottom, where the neck meets the bar, lies
/// at row 6, the dot's top row, below the bar's end at row 5, so the neck
/// covers the one pixel gap over the dot by 159 of 255 and the dot joins
/// the glyph. Every size from 9 to 256 passes.
#[test]
fn at_every_size_the_dot_is_a_whole_pixel_square_apart_from_the_rest() {
    let mut failures = Vec::new();
    for size_pixels in every_size() {
        let glyph = GlyphCoverage::for_size(size_pixels);
        let (bar_start, bar_end) = glyph.bar_columns();
        // Any coverage at all counts as ink here, joined through corners
        // too, so even a faint bridge joins the dot to the glyph.
        let ink = glyph.regions(|coverage| coverage > 0, true);
        let top_label = ink[glyph.top_row() * glyph.side + bar_start];
        let bottom_row = (0..glyph.side)
            .rev()
            .find(|row| !glyph.row_columns(*row, 1).is_empty())
            .expect("the glyph is drawn");
        let dot_label = ink[bottom_row * glyph.side + bar_start];
        if dot_label == top_label {
            failures.push(format!("{size_pixels}: the dot joins the glyph"));
            continue;
        }
        let dot_pixels: Vec<(usize, usize)> = (0..glyph.side * glyph.side)
            .filter(|index| ink[*index] == dot_label)
            .map(|index| (index % glyph.side, index / glyph.side))
            .collect();
        let dot_columns: Vec<usize> = dot_pixels.iter().map(|pixel| pixel.0).collect();
        let dot_rows: Vec<usize> = dot_pixels.iter().map(|pixel| pixel.1).collect();
        let width =
            dot_columns.iter().max().expect("dot") - dot_columns.iter().min().expect("dot") + 1;
        let height = dot_rows.iter().max().expect("dot") - dot_rows.iter().min().expect("dot") + 1;
        let whole = dot_pixels
            .iter()
            .all(|(column, row)| glyph.at(*column, *row) == 255);
        if width != bar_end - bar_start
            || height != width
            || dot_pixels.len() != width * height
            || !whole
            || *dot_columns.iter().min().expect("dot") != bar_start
        {
            failures.push(format!(
                "{size_pixels}: dot is {width} by {height}, {} pixels, whole {whole}, \
                 bar {bar_start}..{bar_end}",
                dot_pixels.len()
            ));
        }
    }
    assert_no_failures(&failures);
}
