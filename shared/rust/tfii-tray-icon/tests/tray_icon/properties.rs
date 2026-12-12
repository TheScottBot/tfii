//! Any size in range and any colours render, with the tile's shape kept: the
//! corners outside the rounded tile are clear, the tile is opaque, its edge
//! is the outline colour, and the buffer is validly premultiplied.

use proptest::prelude::*;
use tfii_tray_icon::{
    MAXIMUM_TRAY_ICON_PIXELS, MINIMUM_TRAY_ICON_PIXELS, TrayIconColours, TrayIconSize,
    TrayIconState, render_template_mask, render_tray_icon,
};

use crate::support::{any_colour, opaque, pixel_at, pixel_bytes};

/// Half a pixel's diagonal. A signed distance changes by at most the
/// distance moved, so a pixel whose centre is further than this outside an
/// edge lies wholly outside it, and likewise inside.
const HALF_PIXEL_DIAGONAL: f64 = std::f64::consts::SQRT_2 / 2.0;

/// Signed distance from a point to the tile, negative inside: a square filling
/// the icon with corners rounded at 22 percent of its size (section 13).
fn distance_to_tile(size_pixels: u32, point_x: f64, point_y: f64) -> f64 {
    let half = f64::from(size_pixels) / 2.0;
    let corner_radius = 0.22 * f64::from(size_pixels);
    let offset_x = (point_x - half).abs() - (half - corner_radius);
    let offset_y = (point_y - half).abs() - (half - corner_radius);
    let outside = offset_x.max(0.0).hypot(offset_y.max(0.0));
    outside + offset_x.max(offset_y).min(0.0) - corner_radius
}

/// One sixteenth of the size, to the nearest pixel, and at least one.
fn outline_pixels(size_pixels: u32) -> f64 {
    f64::from(((size_pixels + 8) / 16).max(1))
}

fn any_state() -> impl Strategy<Value = TrayIconState> {
    prop_oneof![Just(TrayIconState::Active), Just(TrayIconState::Muted)]
}

proptest! {
    #[test]
    fn any_size_and_colours_keep_the_tile_shape(
        size_pixels in MINIMUM_TRAY_ICON_PIXELS..=MAXIMUM_TRAY_ICON_PIXELS,
        panel_fill in any_colour(),
        outline_colour in any_colour(),
        primary_text in any_colour(),
        state in any_state(),
    ) {
        let size = TrayIconSize::new(size_pixels).expect("in range");
        let colours = TrayIconColours { panel_fill, outline_colour, primary_text };
        let image = render_tray_icon(size, &colours, state);
        prop_assert_eq!(image.pixels().len(), size.buffer_length());
        let drawn_outline = colours.for_state(state).outline_colour;
        let outline_width = outline_pixels(size_pixels);
        for row in 0..size_pixels {
            for column in 0..size_pixels {
                let pixel = pixel_at(&image, column, row);
                prop_assert!(
                    pixel.red <= pixel.alpha && pixel.green <= pixel.alpha && pixel.blue <= pixel.alpha,
                    "({}, {}) is not premultiplied", column, row
                );
                let distance = distance_to_tile(
                    size_pixels,
                    f64::from(column) + 0.5,
                    f64::from(row) + 0.5,
                );
                if distance > HALF_PIXEL_DIAGONAL {
                    prop_assert_eq!(pixel.alpha, 0, "corner ({}, {}) is not clear", column, row);
                }
                if distance < -HALF_PIXEL_DIAGONAL {
                    prop_assert_eq!(pixel.alpha, u8::MAX, "tile ({}, {}) is not opaque", column, row);
                }
                if distance < -HALF_PIXEL_DIAGONAL && distance > HALF_PIXEL_DIAGONAL - outline_width {
                    prop_assert_eq!(
                        pixel, opaque(drawn_outline),
                        "edge ({}, {}) is not the outline colour", column, row
                    );
                }
            }
        }
    }

    #[test]
    fn any_size_renders_a_template_mask_inside_the_tile(
        size_pixels in MINIMUM_TRAY_ICON_PIXELS..=MAXIMUM_TRAY_ICON_PIXELS,
        state in any_state(),
    ) {
        let size = TrayIconSize::new(size_pixels).expect("in range");
        let mask = render_template_mask(size, state);
        prop_assert_eq!(mask.pixels().len(), size.buffer_length());
        prop_assert!(pixel_bytes(&mask).iter().any(|pixel| pixel[3] > 0));
        let outline_width = outline_pixels(size_pixels);
        for row in 0..size_pixels {
            for column in 0..size_pixels {
                let distance = distance_to_tile(
                    size_pixels,
                    f64::from(column) + 0.5,
                    f64::from(row) + 0.5,
                );
                if distance > HALF_PIXEL_DIAGONAL - outline_width {
                    prop_assert_eq!(
                        pixel_at(&mask, column, row).alpha, 0,
                        "the mask reaches the edge at ({}, {})", column, row
                    );
                }
            }
        }
    }
}
