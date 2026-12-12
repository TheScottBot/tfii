//! Drawing by supersampled coverage, as Punchline draws its icon: each pixel
//! is sampled on a 4 by 4 grid and takes the mean of what each sample falls
//! on. No rasteriser is needed, and the result is the same on every host.

use crate::colour::{MUTED_SHARE_DENOMINATOR, MUTED_SHARE_NUMERATOR};
use crate::{
    BYTES_PER_PIXEL, InterrobangGeometry, ThemeColour, TrayIconColours, TrayIconError,
    TrayIconSize, TrayIconState,
};

const SAMPLES_PER_AXIS: u16 = 4;
const SAMPLES_PER_PIXEL: u32 = 16;

/// The tile's corners are rounded at 22 percent of its size, as Thyme's and
/// Punchline's are.
const CORNER_RADIUS_SHARE: f64 = 0.22;
/// The outline is a sixteenth of the size, to the nearest whole pixel and at
/// least one, as Thyme's is.
const OUTLINE_DIVISOR: u32 = 16;

/// A rendered tray icon, square, top row first.
///
/// Each pixel is four bytes in the order blue, green, red, alpha, with the
/// colour premultiplied by alpha. On macOS that is a `CGImage` with
/// `kCGBitmapByteOrder32Little | kCGImageAlphaPremultipliedFirst`, the form
/// the drawn panel's presenter and Thyme's use. On Windows it is the 32 bit
/// top down DIB section Thyme's tray icon hands to `CreateIconIndirect`. Only
/// pixels at the tile's rounded edge have partial alpha.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrayIconImage {
    size: TrayIconSize,
    pixels: Vec<u8>,
}

impl TrayIconImage {
    #[must_use]
    pub fn size(&self) -> TrayIconSize {
        self.size
    }

    #[must_use]
    pub fn pixels(&self) -> &[u8] {
        &self.pixels
    }

    #[must_use]
    pub fn into_pixels(self) -> Vec<u8> {
        self.pixels
    }
}

/// The tile: a square filling the icon, with rounded corners and an outline
/// along its edge.
struct Tile {
    half_size: f64,
    corner_radius: f64,
    outline_width: f64,
}

impl Tile {
    fn for_size(size: TrayIconSize) -> Self {
        let size_pixels = size.pixels();
        let outline_pixels = ((size_pixels + OUTLINE_DIVISOR / 2) / OUTLINE_DIVISOR).max(1);
        Self {
            half_size: f64::from(size_pixels) / 2.0,
            corner_radius: CORNER_RADIUS_SHARE * f64::from(size_pixels),
            outline_width: f64::from(outline_pixels),
        }
    }

    /// Signed distance from a point to the tile's outer edge, negative
    /// inside. Written with a square root rather than `hypot`, which is
    /// correctly rounded on every host, so golden images match everywhere.
    fn distance(&self, point_x: f64, point_y: f64) -> f64 {
        let straight_half = self.half_size - self.corner_radius;
        let offset_x = (point_x - self.half_size).abs() - straight_half;
        let offset_y = (point_y - self.half_size).abs() - straight_half;
        let beyond_x = offset_x.max(0.0);
        let beyond_y = offset_y.max(0.0);
        (beyond_x * beyond_x + beyond_y * beyond_y).sqrt() + offset_x.max(offset_y).min(0.0)
            - self.corner_radius
    }
}

/// What one sample falls on.
#[derive(Clone, Copy)]
enum Surface {
    Outside,
    Outline,
    Fill,
    Glyph,
}

/// Classifies every sample of one pixel and hands each to `accumulate`.
/// The glyph is drawn only inside the outline, so the edge is never broken.
fn sample_pixel(
    tile: &Tile,
    geometry: InterrobangGeometry,
    column: u16,
    row: u16,
    mut accumulate: impl FnMut(Surface),
) {
    for sample_row in 0..SAMPLES_PER_AXIS {
        for sample_column in 0..SAMPLES_PER_AXIS {
            let point_x =
                f64::from(column) + (f64::from(sample_column) + 0.5) / f64::from(SAMPLES_PER_AXIS);
            let point_y =
                f64::from(row) + (f64::from(sample_row) + 0.5) / f64::from(SAMPLES_PER_AXIS);
            let distance = tile.distance(point_x, point_y);
            let surface = if distance >= 0.0 {
                Surface::Outside
            } else if distance > -tile.outline_width {
                Surface::Outline
            } else if geometry.covers(point_x, point_y) {
                Surface::Glyph
            } else {
                Surface::Fill
            };
            accumulate(surface);
        }
    }
}

/// The mean of `total` over the samples of one pixel, rounded. Totals are at
/// most 255 per sample, so the mean always fits a channel.
fn sample_mean(total: u32) -> u8 {
    let mean = (total + SAMPLES_PER_PIXEL / 2) / SAMPLES_PER_PIXEL;
    u8::try_from(mean).unwrap_or(u8::MAX)
}

/// Writes every pixel, top row first, from what `shade` returns for it. The
/// caller has already checked that `destination` holds exactly the icon.
fn fill_pixels(
    size: TrayIconSize,
    destination: &mut [u8],
    mut shade: impl FnMut(&Tile, InterrobangGeometry, u16, u16) -> [u8; BYTES_PER_PIXEL],
) {
    let tile = Tile::for_size(size);
    let geometry = InterrobangGeometry::for_size(size);
    let side_pixels = size.side_pixels();
    let coordinates =
        (0..side_pixels).flat_map(|row| (0..side_pixels).map(move |column| (column, row)));
    let (pixels, _) = destination.as_chunks_mut::<BYTES_PER_PIXEL>();
    for ((column, row), pixel) in coordinates.zip(pixels) {
        *pixel = shade(&tile, geometry, column, row);
    }
}

fn check_destination(size: TrayIconSize, destination: &[u8]) -> Result<(), TrayIconError> {
    let expected_bytes = size.buffer_length();
    if destination.len() == expected_bytes {
        Ok(())
    } else {
        Err(TrayIconError::DestinationLengthMismatch {
            expected_bytes,
            actual_bytes: destination.len(),
        })
    }
}

/// Draws the icon in the theme's colours, muted when `state` says so.
#[must_use]
pub fn render_tray_icon(
    size: TrayIconSize,
    colours: &TrayIconColours,
    state: TrayIconState,
) -> TrayIconImage {
    let mut pixels = vec![0; size.buffer_length()];
    draw_tray_icon(size, colours, state, &mut pixels);
    TrayIconImage { size, pixels }
}

/// Draws the icon into a caller's buffer, for the C ABI.
///
/// # Errors
///
/// [`TrayIconError::DestinationLengthMismatch`] unless `destination` is
/// exactly [`TrayIconSize::buffer_length`] bytes; nothing is written then.
pub fn render_tray_icon_into(
    size: TrayIconSize,
    colours: &TrayIconColours,
    state: TrayIconState,
    destination: &mut [u8],
) -> Result<(), TrayIconError> {
    check_destination(size, destination)?;
    draw_tray_icon(size, colours, state, destination);
    Ok(())
}

fn draw_tray_icon(
    size: TrayIconSize,
    colours: &TrayIconColours,
    state: TrayIconState,
    destination: &mut [u8],
) {
    let drawn = colours.for_state(state);
    fill_pixels(size, destination, |tile, geometry, column, row| {
        let mut covered_samples = 0;
        let mut totals = [0_u32; 3];
        sample_pixel(tile, geometry, column, row, |surface| {
            let colour: ThemeColour = match surface {
                Surface::Outside => return,
                Surface::Outline => drawn.outline_colour,
                Surface::Fill => drawn.panel_fill,
                Surface::Glyph => drawn.primary_text,
            };
            covered_samples += 1;
            totals[0] += u32::from(colour.blue);
            totals[1] += u32::from(colour.green);
            totals[2] += u32::from(colour.red);
        });
        // Summing each sample's colour and dividing by every sample, covered
        // or not, is premultiplication by the covered share.
        [
            sample_mean(totals[0]),
            sample_mean(totals[1]),
            sample_mean(totals[2]),
            sample_mean(covered_samples * u32::from(u8::MAX)),
        ]
    });
}

/// Draws the interrobang alone as an alpha mask, for a macOS template image
/// when the theme is System: the system then colours it as the menu bar's
/// own items. The colour bytes are zero, so it is black premultiplied, the
/// form a template image takes, in the same layout as [`TrayIconImage`].
/// Muted, the mask keeps the muted share of its opacity.
#[must_use]
pub fn render_template_mask(size: TrayIconSize, state: TrayIconState) -> TrayIconImage {
    let mut pixels = vec![0; size.buffer_length()];
    draw_template_mask(size, state, &mut pixels);
    TrayIconImage { size, pixels }
}

/// Draws the template mask into a caller's buffer, for the C ABI.
///
/// # Errors
///
/// [`TrayIconError::DestinationLengthMismatch`] unless `destination` is
/// exactly [`TrayIconSize::buffer_length`] bytes; nothing is written then.
pub fn render_template_mask_into(
    size: TrayIconSize,
    state: TrayIconState,
    destination: &mut [u8],
) -> Result<(), TrayIconError> {
    check_destination(size, destination)?;
    draw_template_mask(size, state, destination);
    Ok(())
}

fn draw_template_mask(size: TrayIconSize, state: TrayIconState, destination: &mut [u8]) {
    let (share_numerator, share_denominator) = match state {
        TrayIconState::Active => (1, 1),
        TrayIconState::Muted => (
            u32::from(MUTED_SHARE_NUMERATOR),
            u32::from(MUTED_SHARE_DENOMINATOR),
        ),
    };
    fill_pixels(size, destination, |tile, geometry, column, row| {
        let mut glyph_samples = 0;
        sample_pixel(tile, geometry, column, row, |surface| {
            if matches!(surface, Surface::Glyph) {
                glyph_samples += 1;
            }
        });
        let opacity_total = glyph_samples * u32::from(u8::MAX) * share_numerator;
        let alpha = sample_mean((opacity_total + share_denominator / 2) / share_denominator);
        [0, 0, 0, alpha]
    });
}
