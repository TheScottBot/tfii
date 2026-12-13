//! Painting on a premultiplied BGRA frame: rounded rectangles and rings by
//! their signed distance, coverage masks in a colour, and premultiplied
//! images, each blended source over and clipped to the frame and to a
//! rectangle. Every index is checked, so no shape, however placed, writes
//! outside the frame.

use crate::colour::PanelColour;
use crate::{BYTES_PER_PIXEL, PixelRect};

/// A rectangle of whole pixels, from its first to one past its last.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PixelBox {
    pub(crate) left: usize,
    pub(crate) top: usize,
    pub(crate) right: usize,
    pub(crate) bottom: usize,
}

impl PixelBox {
    pub(crate) fn intersection(self, other: Self) -> Self {
        let left = self.left.max(other.left);
        let top = self.top.max(other.top);
        Self {
            left,
            top,
            right: self.right.min(other.right).max(left),
            bottom: self.bottom.min(other.bottom).max(top),
        }
    }

    /// The whole pixels a rectangle touches, within the frame.
    pub(crate) fn covering(rect: PixelRect, canvas: &Canvas) -> Self {
        let to_index = |value: f64, limit: usize| -> usize {
            if value.is_nan() || value <= 0.0 {
                0
            } else {
                let limit_value = f64::from(u32::try_from(limit).unwrap_or(u32::MAX));
                #[expect(
                    clippy::cast_possible_truncation,
                    clippy::cast_sign_loss,
                    reason = "clamped between 0 and the frame's side just here"
                )]
                let index = value.min(limit_value) as usize;
                index
            }
        };
        Self {
            left: to_index(rect.left.floor(), canvas.width),
            top: to_index(rect.top.floor(), canvas.height),
            right: to_index((rect.left + rect.width).ceil(), canvas.width),
            bottom: to_index((rect.top + rect.height).ceil(), canvas.height),
        }
    }
}

/// A frame being drawn.
pub(crate) struct Canvas<'pixels> {
    pub(crate) pixels: &'pixels mut [u8],
    pub(crate) width: usize,
    pub(crate) height: usize,
}

/// Source over of a colour at a coverage from 0 to 1 onto one pixel.
fn blend_colour(pixel: &mut [u8], colour: PanelColour, coverage: f64) {
    if coverage <= 0.0 || pixel.len() < BYTES_PER_PIXEL {
        return;
    }
    let source = [colour.blue, colour.green, colour.red, u8::MAX];
    // Covered whole, the pixel is the colour, as the blend below gives.
    if coverage >= 1.0 {
        pixel[..BYTES_PER_PIXEL].copy_from_slice(&source);
        return;
    }
    let keep = 1.0 - coverage;
    for (channel, source_channel) in pixel.iter_mut().zip(source) {
        *channel = unit_to_byte(f64::from(source_channel) * coverage + f64::from(*channel) * keep);
    }
}

/// Source over of a premultiplied pixel, its alpha further scaled.
fn blend_premultiplied(pixel: &mut [u8], source: &[u8], opacity: f64) {
    let (Some(source_alpha), true) = (source.get(3), pixel.len() >= BYTES_PER_PIXEL) else {
        return;
    };
    if *source_alpha == 0 || opacity <= 0.0 {
        return;
    }
    let keep = 1.0 - f64::from(*source_alpha) / 255.0 * opacity;
    for (channel, source_channel) in pixel.iter_mut().zip(source) {
        *channel = unit_to_byte(f64::from(*source_channel) * opacity + f64::from(*channel) * keep);
    }
}

/// A value from 0 to 255, rounded, held within a byte.
pub(crate) fn unit_to_byte(value: f64) -> u8 {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "clamped between 0 and 255 just here"
    )]
    let byte = (value + 0.5).clamp(0.0, 255.0) as u8;
    byte
}

/// The signed distance from a point to a rounded rectangle, negative
/// inside.
fn rounded_rect_distance(rect: PixelRect, radius: f64, point_x: f64, point_y: f64) -> f64 {
    let half_width = rect.width / 2.0;
    let half_height = rect.height / 2.0;
    let radius = radius.clamp(0.0, half_width.min(half_height).max(0.0));
    let from_centre_x = (point_x - (rect.left + half_width)).abs() - (half_width - radius);
    let from_centre_y = (point_y - (rect.top + half_height)).abs() - (half_height - radius);
    // Away from the corners one of the two is 0, and the hypotenuse is the
    // other exactly, so it is only worked out within a corner.
    let outside = if from_centre_x > 0.0 && from_centre_y > 0.0 {
        from_centre_x.hypot(from_centre_y)
    } else {
        from_centre_x.max(0.0) + from_centre_y.max(0.0)
    };
    let inside = from_centre_x.max(from_centre_y).min(0.0);
    outside + inside - radius
}

/// The fraction of a pixel inside a rounded rectangle, from the signed
/// distance at its centre.
pub(crate) fn rounded_rect_coverage(
    rect: PixelRect,
    radius: f64,
    column: usize,
    row: usize,
) -> f64 {
    let distance = rounded_rect_distance(rect, radius, to_float(column) + 0.5, to_float(row) + 0.5);
    (0.5 - distance).clamp(0.0, 1.0)
}

pub(crate) fn to_float(index: usize) -> f64 {
    f64::from(u32::try_from(index).unwrap_or(u32::MAX))
}

impl Canvas<'_> {
    pub(crate) fn whole(&self) -> PixelBox {
        PixelBox {
            left: 0,
            top: 0,
            right: self.width,
            bottom: self.height,
        }
    }

    fn pixel_mut(&mut self, column: usize, row: usize) -> Option<&mut [u8]> {
        if column >= self.width || row >= self.height {
            return None;
        }
        let start = (row * self.width + column) * BYTES_PER_PIXEL;
        self.pixels.get_mut(start..start + BYTES_PER_PIXEL)
    }

    /// Fills a rounded rectangle, its edges smoothed, within a clip.
    pub(crate) fn fill_rounded_rect(
        &mut self,
        rect: PixelRect,
        radius: f64,
        colour: PanelColour,
        clip: PixelBox,
    ) {
        let area = PixelBox::covering(rect, self).intersection(clip);
        for row in area.top..area.bottom {
            for column in area.left..area.right {
                let coverage = rounded_rect_coverage(rect, radius, column, row);
                if let Some(pixel) = self.pixel_mut(column, row) {
                    blend_colour(pixel, colour, coverage);
                }
            }
        }
    }

    /// Strokes a rounded rectangle's edge, centred on it, `width` wide.
    pub(crate) fn stroke_rounded_rect(
        &mut self,
        rect: PixelRect,
        radius: f64,
        width: f64,
        colour: PanelColour,
    ) {
        let half_width = width / 2.0;
        let outer = PixelRect {
            left: rect.left - half_width - 1.0,
            top: rect.top - half_width - 1.0,
            width: rect.width + width + 2.0,
            height: rect.height + width + 2.0,
        };
        let area = PixelBox::covering(outer, self);
        for row in area.top..area.bottom {
            for column in area.left..area.right {
                let distance = rounded_rect_distance(
                    rect,
                    radius,
                    to_float(column) + 0.5,
                    to_float(row) + 0.5,
                );
                let coverage = (half_width + 0.5 - distance.abs()).clamp(0.0, width.min(1.0));
                if let Some(pixel) = self.pixel_mut(column, row) {
                    blend_colour(pixel, colour, coverage);
                }
            }
        }
    }

    /// Paints a coverage mask in a colour, its top left at a pixel which may
    /// lie outside the frame, within a clip.
    pub(crate) fn paint_mask(
        &mut self,
        mask: &[u8],
        mask_width: usize,
        mask_left: i64,
        mask_top: i64,
        colour: PanelColour,
        clip: PixelBox,
    ) {
        self.each_source_pixel(
            mask_width,
            mask.len(),
            (mask_left, mask_top),
            clip,
            |pixel, index| {
                if let Some(coverage) = mask.get(index) {
                    blend_colour(pixel, colour, f64::from(*coverage) / 255.0);
                }
            },
        );
    }

    /// Paints a premultiplied BGRA image, at an opacity, within a clip.
    pub(crate) fn paint_image(
        &mut self,
        image: &[u8],
        image_width: usize,
        image_left: i64,
        image_top: i64,
        opacity: f64,
        clip: PixelBox,
    ) {
        self.each_source_pixel(
            image_width,
            image.len() / BYTES_PER_PIXEL,
            (image_left, image_top),
            clip,
            |pixel, index| {
                let start = index * BYTES_PER_PIXEL;
                if let Some(source) = image.get(start..start + BYTES_PER_PIXEL) {
                    blend_premultiplied(pixel, source, opacity);
                }
            },
        );
    }

    /// Calls `paint` with each frame pixel a source covers within the clip,
    /// and the index of the source pixel over it.
    fn each_source_pixel(
        &mut self,
        source_width: usize,
        source_pixel_count: usize,
        (source_left, source_top): (i64, i64),
        clip: PixelBox,
        mut paint: impl FnMut(&mut [u8], usize),
    ) {
        if source_width == 0 {
            return;
        }
        let source_height = source_pixel_count / source_width;
        let area = clip.intersection(self.whole());
        for source_row in 0..source_height {
            let Some(row) = offset_index(source_top, source_row) else {
                continue;
            };
            if row < area.top || row >= area.bottom {
                continue;
            }
            for source_column in 0..source_width {
                let Some(column) = offset_index(source_left, source_column) else {
                    continue;
                };
                if column < area.left || column >= area.right {
                    continue;
                }
                if let Some(pixel) = self.pixel_mut(column, row) {
                    paint(pixel, source_row * source_width + source_column);
                }
            }
        }
    }
}

/// `start + offset` as a frame index, or `None` when it falls before the
/// frame.
fn offset_index(start: i64, offset: usize) -> Option<usize> {
    let offset = i64::try_from(offset).ok()?;
    usize::try_from(start.checked_add(offset)?).ok()
}
