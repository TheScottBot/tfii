//! The glow beneath the panel (shared/theme/README.md, The glow): the
//! panel's shape as coverage, blurred by `glow_passes` box blurs of the
//! floor of `glow_radius` times the scale, at least one pixel, then painted
//! in `glow_colour` at the blurred coverage times `glow_strength`.

use crate::colour::PanelColour;
use crate::paint::{Canvas, PixelBox, rounded_rect_coverage, unit_to_byte};
use crate::{BYTES_PER_PIXEL, PanelTheme, PixelRect};

/// How far in pixels each box blur spreads at a scale.
pub(crate) fn blur_radius_pixels(theme: &PanelTheme, scale: f64) -> u32 {
    crate::frame::float_to_pixels((theme.glow_radius * scale).floor()).max(1)
}

/// How far the glow reaches beyond the panel's edge, in pixels: nothing
/// when the theme draws no glow.
pub(crate) fn reach_pixels(theme: &PanelTheme, scale: f64) -> u32 {
    if theme.draws_glow() {
        theme
            .glow_passes
            .saturating_mul(blur_radius_pixels(theme, scale))
    } else {
        0
    }
}

/// The working memory `paint_glow` uses for a frame: one value a pixel,
/// a line, and the column blur's sums and ring of rows.
pub(crate) fn working_bytes(theme: &PanelTheme, scale: f64, size: crate::FrameSize) -> usize {
    let width = usize::try_from(size.width_pixels).unwrap_or(usize::MAX);
    let height = usize::try_from(size.height_pixels).unwrap_or(usize::MAX);
    let radius = usize::try_from(blur_radius_pixels(theme, scale)).unwrap_or(usize::MAX);
    let values = width
        .saturating_mul(height)
        .saturating_add(width.saturating_mul(radius.saturating_add(3)));
    values.saturating_mul(size_of::<f32>())
}

/// Paints the glow of the panel's shape onto a clear frame.
pub(crate) fn paint_glow(canvas: &mut Canvas, theme: &PanelTheme, scale: f64, panel: PixelRect) {
    if !theme.draws_glow() {
        return;
    }
    let width = canvas.width;
    let height = canvas.height;
    let mut coverage = vec![0.0_f32; width * height];
    let shape = PixelBox::covering(panel, canvas);
    let corner_radius = theme.corner_radius * scale;
    for row in shape.top..shape.bottom {
        for column in shape.left..shape.right {
            #[expect(
                clippy::cast_possible_truncation,
                reason = "a coverage from 0 to 1 needs no more than f32 holds"
            )]
            let value = rounded_rect_coverage(panel, corner_radius, column, row) as f32;
            if let Some(slot) = coverage.get_mut(row * width + column) {
                *slot = value;
            }
        }
    }
    let radius = usize::try_from(blur_radius_pixels(theme, scale)).unwrap_or(1);
    let mut line = vec![0.0_f32; width];
    let mut column_blur = ColumnBlur::new(width, radius);
    for _ in 0..theme.glow_passes {
        for row_values in coverage.chunks_exact_mut(width.max(1)) {
            box_blur(row_values, radius, &mut line);
        }
        column_blur.blur(&mut coverage, height);
    }
    let colour = theme.glow_colour;
    for (pixel, blurred) in canvas
        .pixels
        .as_chunks_mut::<BYTES_PER_PIXEL>()
        .0
        .iter_mut()
        .zip(coverage)
    {
        let alpha = f64::from(blurred) * theme.glow_strength;
        if alpha > 0.0 {
            write_premultiplied(pixel, colour, alpha);
        }
    }
}

fn write_premultiplied(pixel: &mut [u8], colour: PanelColour, alpha: f64) {
    let premultiplied = [
        f64::from(colour.blue) * alpha,
        f64::from(colour.green) * alpha,
        f64::from(colour.red) * alpha,
        255.0 * alpha,
    ];
    for (channel, value) in pixel.iter_mut().zip(premultiplied) {
        *channel = unit_to_byte(value);
    }
}

/// Every value becomes the mean of the `2 × radius + 1` values centred on
/// it, with everything beyond the line counted as 0. The window's sum is
/// kept as it slides, with the values entering and leaving it added and
/// taken away in the same order at every length of line.
fn box_blur(values: &mut [f32], radius: usize, scratch: &mut [f32]) {
    let length = values.len();
    let Some(original) = scratch.get_mut(..length) else {
        return;
    };
    original.copy_from_slice(values);
    #[expect(
        clippy::cast_precision_loss,
        reason = "a blur window is at most a few hundred values"
    )]
    let window = (2 * radius + 1) as f32;
    let mut sum: f32 = original.iter().take(radius).sum();
    let entering_values = original.get(radius..).unwrap_or_default();
    let leaving_values = original.iter().map(Some);
    let leaving_from = (radius + 1).min(length);
    let leaving = std::iter::repeat_n(None, leaving_from).chain(leaving_values);
    let entering = entering_values
        .iter()
        .map(Some)
        .chain(std::iter::repeat(None));
    for ((value, entering), leaving) in values.iter_mut().zip(entering).zip(leaving) {
        if let Some(entering) = entering {
            sum += *entering;
        }
        if let Some(leaving) = leaving {
            sum -= *leaving;
        }
        *value = sum.max(0.0) / window;
    }
}

/// The box blur down every column at once, a row at a time, so memory is
/// read in order rather than a whole frame's width apart. Each column's
/// sums are made in the same order as `box_blur` makes them, so the result
/// is the same to the bit. The rows that have left the window are kept in a
/// ring of `radius + 1` rows, since the frame is blurred in place.
struct ColumnBlur {
    width: usize,
    radius: usize,
    sums: Vec<f32>,
    leaving_rows: Vec<f32>,
}

impl ColumnBlur {
    fn new(width: usize, radius: usize) -> Self {
        Self {
            width,
            radius,
            sums: vec![0.0; width],
            leaving_rows: vec![0.0; width * (radius + 1)],
        }
    }

    fn blur(&mut self, coverage: &mut [f32], height: usize) {
        let width = self.width;
        let radius = self.radius;
        let ring_rows = radius + 1;
        #[expect(
            clippy::cast_precision_loss,
            reason = "a blur window is at most a few hundred values"
        )]
        let window = (2 * radius + 1) as f32;
        self.sums.fill(0.0);
        for row in 0..radius.min(height) {
            for (sum, value) in self
                .sums
                .iter_mut()
                .zip(&coverage[row * width..(row + 1) * width])
            {
                *sum += *value;
            }
        }
        for row in 0..height {
            if row + radius < height {
                let entering = (row + radius) * width;
                for (sum, value) in self
                    .sums
                    .iter_mut()
                    .zip(&coverage[entering..entering + width])
                {
                    *sum += *value;
                }
            }
            if let Some(leaving) = row.checked_sub(radius + 1) {
                let slot = (leaving % ring_rows) * width;
                for (sum, value) in self
                    .sums
                    .iter_mut()
                    .zip(&self.leaving_rows[slot..slot + width])
                {
                    *sum -= *value;
                }
            }
            let slot = (row % ring_rows) * width;
            let current = &mut coverage[row * width..(row + 1) * width];
            self.leaving_rows[slot..slot + width].copy_from_slice(current);
            for (value, sum) in current.iter_mut().zip(&self.sums) {
                *value = sum.max(0.0) / window;
            }
        }
    }
}
