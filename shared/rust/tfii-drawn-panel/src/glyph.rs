//! Glyph images: outlines rasterised by coverage, and colour emoji images
//! decoded and scaled, kept between frames up to a bound.
//!
//! The rasteriser accumulates each line's signed area and cover per pixel
//! and sums them along each row, as font-rs and Thyme's renderer do, so a
//! glyph's edges are smoothed exactly by how much of each pixel they cover.

use std::collections::HashMap;

use rustybuzz::ttf_parser::{self, GlyphId, OutlineBuilder, RasterImageFormat};

use crate::BYTES_PER_PIXEL;
use crate::bounds::{
    MAXIMUM_CACHED_GLYPH_BYTES, MAXIMUM_EMBEDDED_IMAGE_SIDE_PIXELS, MAXIMUM_GLYPH_SIDE_PIXELS,
};

/// Glyphs are placed on quarter pixels across, so text is evenly spaced at
/// any size, and on whole pixels down, since every baseline is whole.
pub(crate) const SUBPIXEL_STEPS: u8 = 4;

/// A curve is drawn as this many lines at most.
const MAXIMUM_CURVE_LINES: usize = 16;

/// A glyph drawn, placed relative to its pen position on the baseline.
#[derive(Debug)]
pub(crate) enum GlyphImage {
    /// Nothing to draw, as for a space.
    Empty,
    /// Coverage from 0 to 255, drawn in the text's colour.
    Mask {
        left: i64,
        top: i64,
        width: usize,
        coverage: Vec<u8>,
    },
    /// A colour image, premultiplied BGRA, drawn as it is.
    Colour {
        left: i64,
        top: i64,
        width: usize,
        pixels: Vec<u8>,
    },
    /// The font has the glyph but it could not be drawn: an image that would
    /// not decode or was too large.
    Undrawable,
}

impl GlyphImage {
    fn held_bytes(&self) -> usize {
        let pixel_bytes = match self {
            Self::Empty | Self::Undrawable => 0,
            Self::Mask { coverage, .. } => coverage.len(),
            Self::Colour { pixels, .. } => pixels.len(),
        };
        pixel_bytes + size_of::<Self>() + size_of::<GlyphKey>()
    }
}

/// Which glyph, in which font of the frame's fonts, at which size in
/// pixels and which quarter pixel across.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct GlyphKey {
    pub(crate) font_index: usize,
    pub(crate) glyph_id: u16,
    pub(crate) size_bits: u64,
    pub(crate) subpixel_step: u8,
}

/// Glyph images kept between frames for the fonts they were drawn from.
/// When the next image would pass the bound, every image is dropped first:
/// typing seldom needs more than a few hundred glyphs, so the cache refills
/// at once, and its size never passes the bound.
#[derive(Debug, Default)]
pub(crate) struct GlyphCache {
    fonts: Vec<(usize, usize, u32)>,
    images: HashMap<GlyphKey, GlyphImage>,
    held_bytes: usize,
}

impl GlyphCache {
    pub(crate) fn held_bytes(&self) -> usize {
        self.held_bytes
    }

    pub(crate) fn release(&mut self) {
        self.images = HashMap::new();
        self.fonts = Vec::new();
        self.held_bytes = 0;
    }

    /// Drops every image when the fonts are not those the images were drawn
    /// from.
    pub(crate) fn use_fonts(&mut self, fonts: Vec<(usize, usize, u32)>) {
        if self.fonts != fonts {
            self.release();
            self.fonts = fonts;
        }
    }

    pub(crate) fn image(
        &mut self,
        key: GlyphKey,
        draw: impl FnOnce() -> GlyphImage,
    ) -> &GlyphImage {
        if !self.images.contains_key(&key) {
            let image = draw();
            let image_bytes = image.held_bytes();
            if self.held_bytes + image_bytes > MAXIMUM_CACHED_GLYPH_BYTES {
                self.images.clear();
                self.images.shrink_to_fit();
                self.held_bytes = 0;
            }
            self.held_bytes += image_bytes;
            self.images.insert(key, image);
        }
        self.images.get(&key).unwrap_or(&GlyphImage::Undrawable)
    }
}

/// A glyph's outline, scaled to pixels and flattened to lines, y down.
#[derive(Default)]
struct FlattenedOutline {
    lines: Vec<[(f64, f64); 2]>,
    start: (f64, f64),
    current: (f64, f64),
    scale: f64,
    offset_x: f64,
}

impl FlattenedOutline {
    fn to_pixels(&self, across: f32, up: f32) -> (f64, f64) {
        (
            f64::from(across) * self.scale + self.offset_x,
            -f64::from(up) * self.scale,
        )
    }

    fn line_to_pixel(&mut self, to: (f64, f64)) {
        self.lines.push([self.current, to]);
        self.current = to;
    }

    fn curve_lines(&self, control_points: &[(f64, f64)]) -> usize {
        let mut length = 0.0;
        let mut previous = self.current;
        for point in control_points {
            length += (point.0 - previous.0).hypot(point.1 - previous.1);
            previous = *point;
        }
        let lines = crate::frame::float_to_pixels((length / 2.0).ceil());
        usize::try_from(lines)
            .unwrap_or(MAXIMUM_CURVE_LINES)
            .clamp(1, MAXIMUM_CURVE_LINES)
    }
}

impl OutlineBuilder for FlattenedOutline {
    fn move_to(&mut self, x: f32, y: f32) {
        self.start = self.to_pixels(x, y);
        self.current = self.start;
    }

    fn line_to(&mut self, x: f32, y: f32) {
        let to = self.to_pixels(x, y);
        self.line_to_pixel(to);
    }

    fn quad_to(&mut self, control_x: f32, control_y: f32, x: f32, y: f32) {
        let control = self.to_pixels(control_x, control_y);
        let end = self.to_pixels(x, y);
        let from = self.current;
        let lines = self.curve_lines(&[control, end]);
        for step in 1..=lines {
            let along = crate::paint::to_float(step) / crate::paint::to_float(lines);
            let before = 1.0 - along;
            let point = (
                before * before * from.0 + 2.0 * before * along * control.0 + along * along * end.0,
                before * before * from.1 + 2.0 * before * along * control.1 + along * along * end.1,
            );
            self.line_to_pixel(point);
        }
    }

    fn curve_to(
        &mut self,
        first_x: f32,
        first_y: f32,
        second_x: f32,
        second_y: f32,
        x: f32,
        y: f32,
    ) {
        let first = self.to_pixels(first_x, first_y);
        let second = self.to_pixels(second_x, second_y);
        let end = self.to_pixels(x, y);
        let from = self.current;
        let lines = self.curve_lines(&[first, second, end]);
        for step in 1..=lines {
            let along = crate::paint::to_float(step) / crate::paint::to_float(lines);
            let before = 1.0 - along;
            let weights = [
                before * before * before,
                3.0 * before * before * along,
                3.0 * before * along * along,
                along * along * along,
            ];
            let point = (
                weights[0] * from.0
                    + weights[1] * first.0
                    + weights[2] * second.0
                    + weights[3] * end.0,
                weights[0] * from.1
                    + weights[1] * first.1
                    + weights[2] * second.1
                    + weights[3] * end.1,
            );
            self.line_to_pixel(point);
        }
    }

    fn close(&mut self) {
        if self.current != self.start {
            self.line_to_pixel(self.start);
        }
    }
}

/// Accumulates signed area and cover, `width + 2` values a row so a line's
/// last pixel and the one after it are always in the row.
struct Accumulator {
    values: Vec<f64>,
    width: usize,
    stride: usize,
    height: usize,
}

impl Accumulator {
    fn new(width: usize, height: usize) -> Self {
        let stride = width + 2;
        Self {
            values: vec![0.0; stride * height],
            width,
            stride,
            height,
        }
    }

    fn add(&mut self, row: usize, column: f64, amount: f64) {
        let column = crate::frame::float_to_pixels(column);
        let Ok(column) = usize::try_from(column) else {
            return;
        };
        if let Some(value) = self
            .values
            .get_mut(row * self.stride + column.min(self.stride - 1))
        {
            *value += amount;
        }
    }

    fn draw_line(&mut self, from: (f64, f64), to: (f64, f64)) {
        let width = crate::paint::to_float(self.width);
        let clamp = |point: (f64, f64)| (point.0.clamp(0.0, width), point.1);
        let (from, to) = (clamp(from), clamp(to));
        if (from.1 - to.1).abs() < f64::EPSILON {
            return;
        }
        let (direction, top, bottom) = if from.1 < to.1 {
            (1.0, from, to)
        } else {
            (-1.0, to, from)
        };
        let slope = (bottom.0 - top.0) / (bottom.1 - top.1);
        let height = crate::paint::to_float(self.height);
        let first_row = top.1.max(0.0).floor();
        let end_row = bottom.1.min(height).ceil();
        let mut crossing_x = top.0 + (first_row.max(top.1) - top.1) * slope;
        let mut row_value = first_row;
        while row_value < end_row {
            let row = usize::try_from(crate::frame::float_to_pixels(row_value)).unwrap_or(0);
            let row_top = row_value.max(top.1);
            let row_bottom = (row_value + 1.0).min(bottom.1);
            let height_in_row = row_bottom - row_top;
            let next_x = crossing_x + slope * height_in_row;
            let signed_height = height_in_row * direction;
            let (left, right) = if crossing_x < next_x {
                (crossing_x, next_x)
            } else {
                (next_x, crossing_x)
            };
            let left_floor = left.floor();
            let right_ceiling = right.ceil();
            if right_ceiling <= left_floor + 1.0 {
                let middle = f64::midpoint(crossing_x, next_x) - left_floor;
                self.add(row, left_floor, signed_height * (1.0 - middle));
                self.add(row, left_floor + 1.0, signed_height * middle);
            } else {
                let inverse_width = 1.0 / (right - left);
                let left_fraction = left - left_floor;
                let first_area = 0.5 * inverse_width * (1.0 - left_fraction).powi(2);
                let right_fraction = right - right_ceiling + 1.0;
                let last_area = 0.5 * inverse_width * right_fraction.powi(2);
                self.add(row, left_floor, signed_height * first_area);
                if (right_ceiling - left_floor - 2.0).abs() < 0.5 {
                    self.add(
                        row,
                        left_floor + 1.0,
                        signed_height * (1.0 - first_area - last_area),
                    );
                } else {
                    let second_area = inverse_width * (1.5 - left_fraction);
                    self.add(
                        row,
                        left_floor + 1.0,
                        signed_height * (second_area - first_area),
                    );
                    let mut column = left_floor + 2.0;
                    while column < right_ceiling - 1.0 {
                        self.add(row, column, signed_height * inverse_width);
                        column += 1.0;
                    }
                    let before_last =
                        second_area + (right_ceiling - left_floor - 3.0) * inverse_width;
                    self.add(
                        row,
                        right_ceiling - 1.0,
                        signed_height * (1.0 - before_last - last_area),
                    );
                }
                self.add(row, right_ceiling, signed_height * last_area);
            }
            crossing_x = next_x;
            row_value += 1.0;
        }
    }

    fn coverage(&self) -> Vec<u8> {
        let mut coverage = Vec::with_capacity(self.width * self.height);
        for row in self.values.chunks_exact(self.stride) {
            let mut sum = 0.0;
            for value in row.iter().take(self.width) {
                sum += value;
                coverage.push(crate::paint::unit_to_byte(sum.abs().min(1.0) * 255.0));
            }
        }
        coverage
    }
}

fn rasterise_outline(
    face: &ttf_parser::Face,
    glyph_id: GlyphId,
    size_pixels: f64,
    offset_x: f64,
) -> Option<GlyphImage> {
    let units_per_em = f64::from(face.units_per_em());
    let mut outline = FlattenedOutline {
        scale: size_pixels / units_per_em,
        offset_x,
        ..FlattenedOutline::default()
    };
    face.outline_glyph(glyph_id, &mut outline)?;
    if outline.lines.is_empty() {
        return Some(GlyphImage::Empty);
    }
    let mut minimum = (f64::INFINITY, f64::INFINITY);
    let mut maximum = (f64::NEG_INFINITY, f64::NEG_INFINITY);
    for point in outline.lines.iter().flatten() {
        minimum = (minimum.0.min(point.0), minimum.1.min(point.1));
        maximum = (maximum.0.max(point.0), maximum.1.max(point.1));
    }
    let left = minimum.0.floor();
    let top = minimum.1.floor();
    let width_pixels = (maximum.0.ceil() - left).max(1.0);
    let height_pixels = (maximum.1.ceil() - top).max(1.0);
    let side_bound = f64::from(MAXIMUM_GLYPH_SIDE_PIXELS);
    if !(width_pixels.is_finite() && height_pixels.is_finite())
        || width_pixels > side_bound
        || height_pixels > side_bound
    {
        return Some(GlyphImage::Undrawable);
    }
    let width = usize::try_from(crate::frame::float_to_pixels(width_pixels)).ok()?;
    let height = usize::try_from(crate::frame::float_to_pixels(height_pixels)).ok()?;
    let mut accumulator = Accumulator::new(width, height);
    for [from, to] in &outline.lines {
        accumulator.draw_line((from.0 - left, from.1 - top), (to.0 - left, to.1 - top));
    }
    Some(GlyphImage::Mask {
        left: float_to_offset(left),
        top: float_to_offset(top),
        width,
        coverage: accumulator.coverage(),
    })
}

fn float_to_offset(value: f64) -> i64 {
    #[expect(
        clippy::cast_possible_truncation,
        reason = "glyph offsets are bounded by the glyph side bound"
    )]
    let offset = value.clamp(-1.0e9, 1.0e9) as i64;
    offset
}

/// Decodes a PNG glyph image to premultiplied BGRA, refusing one larger
/// than the bound before decoding it.
fn decode_png(bytes: &[u8]) -> Option<(usize, usize, Vec<u8>)> {
    let side_bound = MAXIMUM_EMBEDDED_IMAGE_SIDE_PIXELS;
    let mut decoder = png::Decoder::new_with_limits(
        std::io::Cursor::new(bytes),
        png::Limits {
            bytes: usize::try_from(side_bound * side_bound * 8).ok()?,
        },
    );
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().ok()?;
    let information = reader.info();
    if information.width > side_bound || information.height > side_bound {
        return None;
    }
    let mut decoded_bytes = vec![0; reader.output_buffer_size()?];
    let frame = reader.next_frame(&mut decoded_bytes).ok()?;
    let width = usize::try_from(frame.width).ok()?;
    let height = usize::try_from(frame.height).ok()?;
    let channels = match frame.color_type {
        png::ColorType::Rgba => 4,
        png::ColorType::Rgb => 3,
        png::ColorType::GrayscaleAlpha => 2,
        png::ColorType::Grayscale => 1,
        png::ColorType::Indexed => return None,
    };
    let mut pixels = Vec::with_capacity(width * height * BYTES_PER_PIXEL);
    for row in decoded_bytes.chunks(frame.line_size).take(height) {
        for source in row.chunks_exact(channels).take(width) {
            let (red, green, blue, alpha) = match *source {
                [red, green, blue, alpha] => (red, green, blue, alpha),
                [red, green, blue] => (red, green, blue, u8::MAX),
                [grey, alpha] => (grey, grey, grey, alpha),
                [grey] => (grey, grey, grey, u8::MAX),
                _ => return None,
            };
            let opacity = f64::from(alpha) / 255.0;
            pixels.extend([
                crate::paint::unit_to_byte(f64::from(blue) * opacity),
                crate::paint::unit_to_byte(f64::from(green) * opacity),
                crate::paint::unit_to_byte(f64::from(red) * opacity),
                alpha,
            ]);
        }
    }
    (pixels.len() == width * height * BYTES_PER_PIXEL).then_some((width, height, pixels))
}

/// Scales a premultiplied image by averaging the source pixels each target
/// pixel covers.
fn scale_image(
    source: &[u8],
    source_width: usize,
    source_height: usize,
    target_width: usize,
    target_height: usize,
) -> Vec<u8> {
    let mut target = Vec::with_capacity(target_width * target_height * BYTES_PER_PIXEL);
    for target_row in 0..target_height {
        let row_start = target_row * source_height / target_height;
        let row_end = ((target_row + 1) * source_height)
            .div_ceil(target_height)
            .max(row_start + 1);
        for target_column in 0..target_width {
            let column_start = target_column * source_width / target_width;
            let column_end = ((target_column + 1) * source_width)
                .div_ceil(target_width)
                .max(column_start + 1);
            let mut sums = [0.0; BYTES_PER_PIXEL];
            let mut count = 0.0;
            for row in row_start..row_end.min(source_height) {
                for column in column_start..column_end.min(source_width) {
                    let start = (row * source_width + column) * BYTES_PER_PIXEL;
                    if let Some(pixel) = source.get(start..start + BYTES_PER_PIXEL) {
                        for (sum, channel) in sums.iter_mut().zip(pixel) {
                            *sum += f64::from(*channel);
                        }
                        count += 1.0;
                    }
                }
            }
            let count = if count > 0.0 { count } else { 1.0 };
            target.extend(sums.map(|sum| crate::paint::unit_to_byte(sum / count)));
        }
    }
    target
}

/// The strikes of an `sbix` table tried for a size: the smallest at least
/// as large first, then larger ones, then smaller ones from the largest
/// down, so an image is scaled down where one can be.
fn sbix_strike_order(strike_sizes: &[u16], pixels_per_em: u16) -> Vec<usize> {
    let mut order: Vec<usize> = (0..strike_sizes.len()).collect();
    order.sort_by_key(|index| {
        let size = strike_sizes[*index];
        if size >= pixels_per_em {
            (0, size)
        } else {
            (1, u16::MAX - size)
        }
    });
    order
}

/// The glyph's embedded image nearest the size: in an `sbix` table, from
/// the nearest strike that has one, since a font such as `Apple Color
/// Emoji` leaves some glyphs out of some strikes; in the other tables, as
/// they choose.
fn raster_image<'face>(
    face: &'face ttf_parser::Face<'face>,
    glyph_id: GlyphId,
    pixels_per_em: u16,
) -> Option<ttf_parser::RasterGlyphImage<'face>> {
    let Some(sbix) = face.tables().sbix else {
        return face.glyph_raster_image(glyph_id, pixels_per_em);
    };
    let strikes: Vec<_> = sbix
        .strikes
        .into_iter()
        .take(MAXIMUM_STRIKES_SEARCHED)
        .collect();
    let strike_sizes: Vec<u16> = strikes.iter().map(|strike| strike.pixels_per_em).collect();
    sbix_strike_order(&strike_sizes, pixels_per_em)
        .into_iter()
        .find_map(|index| strikes[index].get(glyph_id))
}

/// Strikes looked through for a glyph: real fonts have a handful.
const MAXIMUM_STRIKES_SEARCHED: usize = 64;

/// Whether the face draws glyphs as embedded images.
pub(crate) fn has_raster_images(face: &ttf_parser::Face) -> bool {
    let tables = face.tables();
    tables.sbix.is_some() || tables.cbdt.is_some() || tables.ebdt.is_some() || tables.bdat.is_some()
}

fn colour_image(
    face: &ttf_parser::Face,
    glyph_id: GlyphId,
    size_pixels: f64,
) -> Option<GlyphImage> {
    let pixels_per_em =
        u16::try_from(crate::frame::float_to_pixels(size_pixels.ceil())).unwrap_or(u16::MAX);
    let image = raster_image(face, glyph_id, pixels_per_em)?;
    if image.format != RasterImageFormat::PNG || image.pixels_per_em == 0 {
        return Some(GlyphImage::Undrawable);
    }
    let Some((source_width, source_height, pixels)) = decode_png(image.data) else {
        return Some(GlyphImage::Undrawable);
    };
    let ratio = size_pixels / f64::from(image.pixels_per_em);
    let target_width = usize::try_from(crate::frame::float_to_pixels(
        (crate::paint::to_float(source_width) * ratio)
            .round()
            .max(1.0),
    ))
    .ok()?;
    let target_height = usize::try_from(crate::frame::float_to_pixels(
        (crate::paint::to_float(source_height) * ratio)
            .round()
            .max(1.0),
    ))
    .ok()?;
    let scaled = scale_image(
        &pixels,
        source_width,
        source_height,
        target_width,
        target_height,
    );
    let left = (f64::from(image.x) * ratio).round();
    let bottom = (f64::from(image.y) * ratio).round();
    Some(GlyphImage::Colour {
        left: float_to_offset(left),
        top: float_to_offset(-bottom) - i64::try_from(target_height).ok()?,
        width: target_width,
        pixels: scaled,
    })
}

/// Draws a glyph at a size in pixels, shifted right by a fraction of a
/// pixel: a colour image if the font has one, else its outline.
pub(crate) fn draw_glyph(
    face: &ttf_parser::Face,
    glyph_id: u16,
    size_pixels: f64,
    subpixel_step: u8,
) -> GlyphImage {
    let glyph = GlyphId(glyph_id);
    if let Some(image) = colour_image(face, glyph, size_pixels) {
        return image;
    }
    let offset_x = f64::from(subpixel_step) / f64::from(SUBPIXEL_STEPS);
    rasterise_outline(face, glyph, size_pixels, offset_x).unwrap_or(GlyphImage::Empty)
}
