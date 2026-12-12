//! Where the interrobang's strokes fall at one size.
//!
//! Every proportion is a percentage of the icon's size or of the stroke,
//! rounded to whole pixels in integer arithmetic before anything is drawn, so
//! the straight strokes sit on pixel boundaries and the result is the same
//! on every host. The hook is the one curve; its extremes are snapped too,
//! so its outer left, right and top edges are whole pixels.

use std::ops::Range;

use crate::TrayIconSize;

/// The stroke is a tenth of the size, as Thyme's clock hands are.
const STROKE_DIVISOR: u32 = 10;
/// The glyph runs from 15 to 85 percent of the size, leaving the tile's
/// outline and corners clear at every size.
const GLYPH_TOP_PERCENT: u32 = 15;
const GLYPH_BOTTOM_PERCENT: u32 = 85;
/// The gap between the stem and the hook's inner edge, on each side: 12
/// percent of the size, and never narrower than a stroke, so the counters
/// stay open at 16 pixels.
const COUNTER_PERCENT: u32 = 12;
/// The hook is seven tenths as tall as it is wide, so it leaves room below
/// it for the stem to show on its own, which is what makes it read as the
/// exclamation mark's bar rather than a question mark's stem.
const HOOK_HEIGHT_TENTHS_OF_WIDTH: u32 = 7;
/// Where the hook's right side stops curving and the neck sets off back to
/// the stem: the direction falling 4 in 7 below the hook's centre, about 30
/// degrees, measured on the ring as if it were a circle.
const NECK_START_FALL: f64 = 4.0;
const NECK_START_RUN: f64 = 7.0;

fn rounded_percentage(size_pixels: u32, percent: u32) -> u32 {
    (size_pixels * percent + 50) / 100
}

/// Half a stroke, rounded, and at least one pixel: the gap between the stem
/// and the dot, and how far the exclamation bar rises above the hook.
fn half_stroke_step(stroke_pixels: u32) -> u32 {
    stroke_pixels.div_ceil(2)
}

/// The interrobang at one size: a question mark's hook, an exclamation
/// mark's bar that is also the question mark's stem, and one shared dot.
///
/// The bar is centred and runs the glyph's full height down to the gap over
/// the dot, rising half a stroke above the hook so the exclamation mark reads
/// on its own. The hook is the upper part of an elliptical ring centred on
/// the bar. On the left it ends a little below the ring's centre, cut flat,
/// so its free end points down and to the left with an open gap of at least
/// a stroke between it and the bar: no bowl closes there. On the right it
/// comes down to about 30 degrees below the centre, and a straight neck of
/// one stroke turns from there back into the bar, as a question mark's
/// curve turns into its stem. Below the neck the bar continues alone, then a
/// gap, then the dot, a stroke square.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InterrobangGeometry {
    stroke_pixels: u32,
    /// How far the hook's left end reaches below its centre, and also the
    /// gap over the dot and the bar's rise above the hook.
    step_pixels: u32,
    stem_left: u32,
    stem_top: u32,
    stem_end: u32,
    dot_top: u32,
    dot_end: u32,
    hook_top: u32,
    hook_bottom: u32,
    /// The hook is held in half pixels, since an odd stroke centres the
    /// ring on a half pixel.
    hook_centre_x_halves: u32,
    hook_centre_y_halves: u32,
    hook_outer_half_width_halves: u32,
    hook_outer_half_height_halves: u32,
}

impl InterrobangGeometry {
    #[must_use]
    pub fn for_size(size: TrayIconSize) -> Self {
        let size_pixels = size.pixels();
        let stroke_pixels = ((size_pixels + STROKE_DIVISOR / 2) / STROKE_DIVISOR).max(1);
        let step = half_stroke_step(stroke_pixels);
        let stem_left = (size_pixels - stroke_pixels).div_ceil(2);
        let stem_top = rounded_percentage(size_pixels, GLYPH_TOP_PERCENT);
        let dot_end = rounded_percentage(size_pixels, GLYPH_BOTTOM_PERCENT);
        let dot_top = dot_end - stroke_pixels;
        let stem_end = dot_top - step;

        let counter_pixels = rounded_percentage(size_pixels, COUNTER_PERCENT).max(stroke_pixels);
        // From the bar's centre line out: half the bar, the counter, then
        // the ring's own stroke, in half pixels.
        let hook_outer_half_width_halves = stroke_pixels + 2 * counter_pixels + 2 * stroke_pixels;
        let hook_outer_half_height_halves =
            (hook_outer_half_width_halves * HOOK_HEIGHT_TENTHS_OF_WIDTH + 5) / 10;
        let hook_top = stem_top + step;
        // The full height in pixels equals the half height in half pixels.
        let hook_bottom = hook_top + hook_outer_half_height_halves;

        Self {
            stroke_pixels,
            step_pixels: step,
            stem_left,
            stem_top,
            stem_end,
            dot_top,
            dot_end,
            hook_top,
            hook_bottom,
            hook_centre_x_halves: 2 * stem_left + stroke_pixels,
            hook_centre_y_halves: 2 * hook_top + hook_outer_half_height_halves,
            hook_outer_half_width_halves,
            hook_outer_half_height_halves,
        }
    }

    /// The width of every stroke, in whole pixels.
    #[must_use]
    pub fn stroke_pixels(self) -> u32 {
        self.stroke_pixels
    }

    /// The columns of the bar and of the dot below it.
    #[must_use]
    pub fn stem_columns(self) -> Range<u32> {
        self.stem_left..self.stem_left + self.stroke_pixels
    }

    /// The rows of the bar, from above the hook to the gap over the dot.
    #[must_use]
    pub fn stem_rows(self) -> Range<u32> {
        self.stem_top..self.stem_end
    }

    /// The rows where the bar stands alone, below the hook. Empty at the
    /// smallest sizes, where the hook reaches the gap.
    #[must_use]
    pub fn free_stem_rows(self) -> Range<u32> {
        self.hook_bottom.min(self.stem_end)..self.stem_end
    }

    /// The rows where the bar shows above the hook.
    #[must_use]
    pub fn bar_above_hook_rows(self) -> Range<u32> {
        self.stem_top..self.hook_top
    }

    /// The rows from the hook's centre down to its bottom, where the left
    /// counter must stay open: nothing of the hook touches the column just
    /// left of the bar.
    #[must_use]
    pub fn open_counter_rows(self) -> Range<u32> {
        self.hook_centre_y_halves.div_ceil(2)..self.hook_bottom.min(self.stem_end)
    }

    /// The rows of the dot.
    #[must_use]
    pub fn dot_rows(self) -> Range<u32> {
        self.dot_top..self.dot_end
    }

    /// Whether a point, in pixels from the icon's top left corner, lies on
    /// the interrobang.
    pub(crate) fn covers(self, point_x: f64, point_y: f64) -> bool {
        let within_stem_columns = point_x >= f64::from(self.stem_left)
            && point_x < f64::from(self.stem_left + self.stroke_pixels);
        if within_stem_columns
            && ((point_y >= f64::from(self.stem_top) && point_y < f64::from(self.stem_end))
                || (point_y >= f64::from(self.dot_top) && point_y < f64::from(self.dot_end)))
        {
            return true;
        }
        self.hook_covers(point_x, point_y)
    }

    fn hook_covers(self, point_x: f64, point_y: f64) -> bool {
        // Nothing of the hook reaches the gap over the dot. At the golden
        // sizes the hook ends above the bar's end anyway; at the smallest
        // sizes it would otherwise run into the gap and join the dot.
        let bar_end = f64::from(self.stem_end);
        if point_y >= bar_end {
            return false;
        }
        let centre_x = f64::from(self.hook_centre_x_halves) / 2.0;
        let centre_y = f64::from(self.hook_centre_y_halves) / 2.0;
        let from_centre_x = point_x - centre_x;
        let from_centre_y = point_y - centre_y;
        let outer_half_width = f64::from(self.hook_outer_half_width_halves) / 2.0;
        let outer_half_height = f64::from(self.hook_outer_half_height_halves) / 2.0;
        let stroke = f64::from(self.stroke_pixels);
        let within_ellipse = |half_width: f64, half_height: f64| {
            let scaled_x = from_centre_x / half_width;
            let scaled_y = from_centre_y / half_height;
            scaled_x * scaled_x + scaled_y * scaled_y < 1.0
        };
        let on_ring = within_ellipse(outer_half_width, outer_half_height)
            && !within_ellipse(outer_half_width - stroke, outer_half_height - stroke);
        if on_ring {
            let upper_half = from_centre_y <= 0.0;
            let left_end = from_centre_x < 0.0 && from_centre_y <= f64::from(self.step_pixels);
            let right_side_above_the_neck = from_centre_x > 0.0
                && from_centre_y / outer_half_height * NECK_START_RUN
                    <= from_centre_x / outer_half_width * NECK_START_FALL;
            if upper_half || left_end || right_side_above_the_neck {
                return true;
            }
        }
        // The neck runs from the ring's centre line at the neck's start to
        // the bar's centre at the hook's bottom, or at the bar's end where
        // that is higher, so the neck always meets the bar.
        let direction_length =
            (NECK_START_RUN * NECK_START_RUN + NECK_START_FALL * NECK_START_FALL).sqrt();
        let neck_start_x =
            centre_x + (outer_half_width - stroke / 2.0) * NECK_START_RUN / direction_length;
        let neck_start_y =
            centre_y + (outer_half_height - stroke / 2.0) * NECK_START_FALL / direction_length;
        let neck_end_y = (centre_y + outer_half_height).min(bar_end);
        point_y <= neck_end_y
            && distance_to_segment(
                (point_x, point_y),
                (neck_start_x, neck_start_y),
                (centre_x, neck_end_y),
            ) < stroke / 2.0
    }
}

/// Distance from a point to a line segment, with a square root rather than
/// `hypot` so the result is the same on every host.
fn distance_to_segment(point: (f64, f64), start: (f64, f64), end: (f64, f64)) -> f64 {
    let along_x = end.0 - start.0;
    let along_y = end.1 - start.1;
    let projection = ((point.0 - start.0) * along_x + (point.1 - start.1) * along_y)
        / (along_x * along_x + along_y * along_y);
    let clamped = projection.clamp(0.0, 1.0);
    let offset_x = point.0 - (start.0 + clamped * along_x);
    let offset_y = point.1 - (start.1 + clamped * along_y);
    (offset_x * offset_x + offset_y * offset_y).sqrt()
}
