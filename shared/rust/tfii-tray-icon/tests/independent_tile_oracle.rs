//! Independent probes of the tray icon's tile (test-T19), against a reference
//! written here from section 13 alone: a rounded square filling the icon,
//! corners at 22 percent of the size, an outline of one sixteenth of the size
//! to the nearest pixel and at least one, premultiplied top down BGRA.
//!
//! Every probe draws with three colours that each own one channel: a black
//! tile, a blue outline and a red interrobang. In the premultiplied buffer the
//! blue byte is then the outline's coverage, the red byte the glyph's and the
//! alpha byte the tile's, so each can be measured on its own.

// The shared fixtures of the crate's own tests (datum 0.7); this binary
// uses only the Thyme theme from them.
#[allow(dead_code, reason = "only some shared fixtures are used here")]
#[path = "tray_icon/support.rs"]
mod support;

use std::f64::consts::PI;

use tfii_tray_icon::{
    BYTES_PER_PIXEL, MAXIMUM_TRAY_ICON_PIXELS, MINIMUM_TRAY_ICON_PIXELS, ThemeColour,
    TrayIconColours, TrayIconImage, TrayIconSize, TrayIconState, render_template_mask,
    render_tray_icon,
};

use crate::support::thyme_colours;

const CHANNEL_OWNING_COLOURS: TrayIconColours = TrayIconColours {
    panel_fill: ThemeColour::new(0, 0, 0),
    outline_colour: ThemeColour::new(0, 0, 255),
    primary_text: ThemeColour::new(255, 0, 0),
};

const BLUE_BYTE: usize = 0;
const GREEN_BYTE: usize = 1;
const RED_BYTE: usize = 2;
const ALPHA_BYTE: usize = 3;

/// Half a pixel's diagonal: a signed distance moves by at most this much
/// within a pixel, so a centre further than this from an edge puts the whole
/// pixel on one side of it.
const HALF_PIXEL_DIAGONAL: f64 = std::f64::consts::SQRT_2 / 2.0;

fn every_size() -> impl Iterator<Item = u32> {
    MINIMUM_TRAY_ICON_PIXELS..=MAXIMUM_TRAY_ICON_PIXELS
}

fn checked_size(size_pixels: u32) -> TrayIconSize {
    TrayIconSize::new(size_pixels).expect("every probed size is in range")
}

fn channel_owning_icon(size_pixels: u32) -> TrayIconImage {
    render_tray_icon(
        checked_size(size_pixels),
        &CHANNEL_OWNING_COLOURS,
        TrayIconState::Active,
    )
}

fn byte_at(image: &TrayIconImage, column: u32, row: u32, byte: usize) -> u8 {
    let size_pixels = image.size().pixels();
    let pixel_index = usize::try_from(row * size_pixels + column).expect("small");
    image.pixels()[pixel_index * BYTES_PER_PIXEL + byte]
}

/// The sum of one byte over the image, in whole pixels of full coverage.
fn covered_pixels(image: &TrayIconImage, byte: usize) -> f64 {
    let total: u32 = image
        .pixels()
        .as_chunks::<BYTES_PER_PIXEL>()
        .0
        .iter()
        .map(|pixel| u32::from(pixel[byte]))
        .sum();
    f64::from(total) / 255.0
}

/// The reference outline width: a sixteenth of the size, nearest pixel, at
/// least one.
fn reference_outline_pixels(size_pixels: u32) -> u32 {
    // Rounded half up in thirty seconds: twice the size, plus half of 32.
    ((2 * size_pixels + 16) / 32).max(1)
}

fn reference_corner_radius(size_pixels: u32) -> f64 {
    0.22 * f64::from(size_pixels)
}

/// Signed distance to a rounded square spanning `inset..size - inset` on both
/// axes with corners of `radius`, negative inside.
fn rounded_square_distance(
    size_pixels: u32,
    inset: f64,
    radius: f64,
    point_x: f64,
    point_y: f64,
) -> f64 {
    let half = f64::from(size_pixels) / 2.0;
    let straight_half = half - inset - radius;
    let offset_x = (point_x - half).abs() - straight_half;
    let offset_y = (point_y - half).abs() - straight_half;
    offset_x.max(0.0).hypot(offset_y.max(0.0)) + offset_x.max(offset_y).min(0.0) - radius
}

/// The area of a rounded square of side `side` and corner `radius`.
fn rounded_square_area(side: f64, radius: f64) -> f64 {
    side * side - (4.0 - PI) * radius * radius
}

struct ReferenceTile {
    size_pixels: u32,
    outline_pixels: f64,
    corner_radius: f64,
}

impl ReferenceTile {
    fn for_size(size_pixels: u32) -> Self {
        Self {
            size_pixels,
            outline_pixels: f64::from(reference_outline_pixels(size_pixels)),
            corner_radius: reference_corner_radius(size_pixels),
        }
    }

    fn outer_distance(&self, point_x: f64, point_y: f64) -> f64 {
        rounded_square_distance(self.size_pixels, 0.0, self.corner_radius, point_x, point_y)
    }

    /// The inner edge of the outline: the outer edge moved inwards by the
    /// outline's width, so its corners are rounded at the radius less that.
    fn inner_distance(&self, point_x: f64, point_y: f64) -> f64 {
        rounded_square_distance(
            self.size_pixels,
            self.outline_pixels,
            self.corner_radius - self.outline_pixels,
            point_x,
            point_y,
        )
    }

    fn tile_area(&self) -> f64 {
        rounded_square_area(f64::from(self.size_pixels), self.corner_radius)
    }

    fn outline_area(&self) -> f64 {
        self.tile_area()
            - rounded_square_area(
                f64::from(self.size_pixels) - 2.0 * self.outline_pixels,
                self.corner_radius - self.outline_pixels,
            )
    }

    /// The share of one pixel inside the tile and inside the outline band,
    /// by a 16 by 16 grid, four times finer on each axis than the crate's.
    fn fine_coverage(&self, column: u32, row: u32) -> (f64, f64) {
        let mut inside_tile = 0_u32;
        let mut inside_outline = 0_u32;
        for sample_row in 0..16_u32 {
            for sample_column in 0..16_u32 {
                let point_x = f64::from(column) + (f64::from(sample_column) + 0.5) / 16.0;
                let point_y = f64::from(row) + (f64::from(sample_row) + 0.5) / 16.0;
                if self.outer_distance(point_x, point_y) < 0.0 {
                    inside_tile += 1;
                    if self.inner_distance(point_x, point_y) >= 0.0 {
                        inside_outline += 1;
                    }
                }
            }
        }
        (
            f64::from(inside_tile) / 256.0,
            f64::from(inside_outline) / 256.0,
        )
    }
}

/// A one pixel ring of outline changes its area by about four times the
/// size, and one pixel of corner radius changes the tile's by about 0.38
/// times the size; the crate's 4 by 4 sampling must land much closer than
/// either, so both faults are seen at every size.
fn area_tolerance(size_pixels: u32) -> f64 {
    0.12 * f64::from(size_pixels) + 0.5
}

#[test]
fn the_tile_and_outline_areas_match_the_reference_at_every_size() {
    let mut mismatches = Vec::new();
    for size_pixels in every_size() {
        let reference = ReferenceTile::for_size(size_pixels);
        let image = channel_owning_icon(size_pixels);
        let tile_area = covered_pixels(&image, ALPHA_BYTE);
        let outline_area = covered_pixels(&image, BLUE_BYTE);
        let tolerance = area_tolerance(size_pixels);
        if (tile_area - reference.tile_area()).abs() > tolerance {
            mismatches.push(format!(
                "{size_pixels}: tile area {tile_area:.2}, reference {:.2}",
                reference.tile_area()
            ));
        }
        if (outline_area - reference.outline_area()).abs() > tolerance {
            mismatches.push(format!(
                "{size_pixels}: outline area {outline_area:.2}, reference {:.2}",
                reference.outline_area()
            ));
        }
    }
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n"));
}

#[test]
fn every_pixel_is_close_to_the_finer_reference_and_exact_where_it_is_whole() {
    let mut mismatches = Vec::new();
    for size_pixels in every_size() {
        let reference = ReferenceTile::for_size(size_pixels);
        let image = channel_owning_icon(size_pixels);
        for row in 0..size_pixels {
            for column in 0..size_pixels {
                let centre_x = f64::from(column) + 0.5;
                let centre_y = f64::from(row) + 0.5;
                let alpha = byte_at(&image, column, row, ALPHA_BYTE);
                let blue = byte_at(&image, column, row, BLUE_BYTE);
                let outer = reference.outer_distance(centre_x, centre_y);
                let inner = reference.inner_distance(centre_x, centre_y);
                let wholly_outside = outer > HALF_PIXEL_DIAGONAL;
                let wholly_inside = outer < -HALF_PIXEL_DIAGONAL;
                let wholly_in_band = wholly_inside && inner > HALF_PIXEL_DIAGONAL;
                let wholly_within_outline = inner < -HALF_PIXEL_DIAGONAL;
                let expectation = if wholly_outside {
                    Some((0, 0))
                } else if wholly_in_band {
                    Some((255, 255))
                } else if wholly_within_outline {
                    Some((255, 0))
                } else {
                    None
                };
                if let Some((expected_alpha, expected_blue)) = expectation {
                    if (alpha, blue) != (expected_alpha, expected_blue) {
                        mismatches.push(format!(
                            "{size_pixels}: ({column}, {row}) alpha {alpha} blue {blue}, \
                             expected {expected_alpha} and {expected_blue}"
                        ));
                    }
                    continue;
                }
                // An edge pixel: the crate samples 16 points where this
                // reference samples 256, so they differ by a few samples.
                let (tile_share, outline_share) = reference.fine_coverage(column, row);
                let alpha_share = f64::from(alpha) / 255.0;
                let blue_share = f64::from(blue) / 255.0;
                if (alpha_share - tile_share).abs() > 0.2
                    || (blue_share - outline_share).abs() > 0.2
                {
                    mismatches.push(format!(
                        "{size_pixels}: edge ({column}, {row}) alpha {alpha_share:.3} blue \
                         {blue_share:.3}, reference {tile_share:.3} and {outline_share:.3}"
                    ));
                }
            }
        }
    }
    assert!(
        mismatches.is_empty(),
        "{} mismatches, first: {}",
        mismatches.len(),
        mismatches
            .iter()
            .take(12)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
}

#[test]
fn the_tile_and_outline_are_symmetric_under_both_mirrors_and_the_diagonal() {
    for size_pixels in every_size() {
        let image = channel_owning_icon(size_pixels);
        let last = size_pixels - 1;
        for row in 0..size_pixels {
            for column in 0..size_pixels {
                for byte in [ALPHA_BYTE, BLUE_BYTE] {
                    let here = byte_at(&image, column, row, byte);
                    for (mirror_column, mirror_row) in
                        [(last - column, row), (column, last - row), (row, column)]
                    {
                        assert_eq!(
                            here,
                            byte_at(&image, mirror_column, mirror_row, byte),
                            "{size_pixels}: byte {byte} at ({column}, {row}) against \
                             ({mirror_column}, {mirror_row})"
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn every_pixel_is_premultiplied_and_the_tile_is_opaque_at_every_size_and_state() {
    let colour_sets = [
        CHANNEL_OWNING_COLOURS,
        TrayIconColours {
            panel_fill: ThemeColour::new(255, 255, 255),
            outline_colour: ThemeColour::new(255, 255, 255),
            primary_text: ThemeColour::new(255, 255, 255),
        },
        thyme_colours(),
    ];
    for size_pixels in every_size() {
        let reference = ReferenceTile::for_size(size_pixels);
        for colours in &colour_sets {
            for state in [TrayIconState::Active, TrayIconState::Muted] {
                let image = render_tray_icon(checked_size(size_pixels), colours, state);
                for row in 0..size_pixels {
                    for column in 0..size_pixels {
                        let alpha = byte_at(&image, column, row, ALPHA_BYTE);
                        for byte in [BLUE_BYTE, GREEN_BYTE, RED_BYTE] {
                            assert!(
                                byte_at(&image, column, row, byte) <= alpha,
                                "{size_pixels}: ({column}, {row}) byte {byte} above alpha {alpha}"
                            );
                        }
                        let centre_x = f64::from(column) + 0.5;
                        let centre_y = f64::from(row) + 0.5;
                        if reference.outer_distance(centre_x, centre_y) < -HALF_PIXEL_DIAGONAL {
                            assert_eq!(alpha, 255, "{size_pixels}: ({column}, {row}) inside");
                        }
                    }
                }
            }
        }
        let mask = render_template_mask(checked_size(size_pixels), TrayIconState::Active);
        assert!(
            mask.pixels()
                .as_chunks::<BYTES_PER_PIXEL>()
                .0
                .iter()
                .all(|pixel| pixel[..ALPHA_BYTE] == [0, 0, 0]),
            "{size_pixels}: the mask carries colour"
        );
    }
}

/// A stable digest of every size in both states, printed so a build at
/// another optimisation level can be compared with this one.
#[test]
fn rendering_is_repeatable_and_its_digest_is_printed_for_comparison_across_builds() {
    let thyme = thyme_colours();
    let mut digest: u64 = 0xcbf2_9ce4_8422_2325;
    for size_pixels in every_size() {
        for state in [TrayIconState::Active, TrayIconState::Muted] {
            let first = render_tray_icon(checked_size(size_pixels), &thyme, state);
            let second = render_tray_icon(checked_size(size_pixels), &thyme, state);
            assert_eq!(
                first, second,
                "{size_pixels} {state:?} differs between runs"
            );
            let mask = render_template_mask(checked_size(size_pixels), state);
            for byte in first.pixels().iter().chain(mask.pixels()) {
                digest ^= u64::from(*byte);
                digest = digest.wrapping_mul(0x0100_0000_01b3);
            }
        }
    }
    println!("tray icon digest over every size and state: {digest:#018x}");
}
