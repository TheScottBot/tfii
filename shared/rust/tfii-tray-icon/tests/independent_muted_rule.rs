//! Independent probes of the muted icon (test-T19), against a reference
//! written here from the adopted rule: each channel keeps three eighths of
//! its distance from the panel fill, rounded half away from zero, with one
//! step kept where that rounds to nothing. Where that does not lower the
//! WCAG contrast with the tile, the share drops to two, one and then no
//! eighths, the one step rule holding at each, and the first share whose
//! contrast is strictly below the active one is kept; if none is, the colour
//! stays as it is. Checked over every pair of channel values, random and
//! adversarial themes, in the rendered pixels, and at the extremes.

// The shared fixtures and checks of the crate's own tests (datum 0.7); this
// binary uses only some of them.
#[allow(dead_code, reason = "only some shared fixtures are used here")]
#[path = "tray_icon/support.rs"]
mod support;

use proptest::prelude::*;
use tfii_tray_icon::{
    BYTES_PER_PIXEL, MAXIMUM_TRAY_ICON_PIXELS, MINIMUM_TRAY_ICON_PIXELS, ThemeColour,
    TrayIconColours, TrayIconSize, TrayIconState, render_template_mask, render_tray_icon,
};

use crate::support::{any_colour, contrast_ratio, opaque, pixel_at, thyme_colours};

/// The reference channel: `eighths` eighths of the distance from the tile,
/// rounded half away from zero, and at least one step if the channel
/// differs from the tile's at all.
fn reference_channel_at_share(active: u8, tile: u8, eighths: i32) -> u8 {
    let distance = i32::from(active) - i32::from(tile);
    // The magnitude in sixteenths, so the rounding is half up on the size
    // and no division rounds towards zero.
    let magnitude = (distance.abs() * eighths * 2 + 8) / 16;
    let kept = if magnitude == 0 && distance != 0 {
        1
    } else {
        magnitude
    };
    u8::try_from(i32::from(tile) + kept * distance.signum()).expect("between tile and active")
}

fn reference_at_share(colour: ThemeColour, tile: ThemeColour, eighths: i32) -> ThemeColour {
    ThemeColour::new(
        reference_channel_at_share(colour.red, tile.red, eighths),
        reference_channel_at_share(colour.green, tile.green, eighths),
        reference_channel_at_share(colour.blue, tile.blue, eighths),
    )
}

/// The reference muted colour: the largest share of three, two, one and no
/// eighths whose contrast with the tile is strictly below the colour's own,
/// or the colour itself when no share lowers it.
fn reference_muted(colour: ThemeColour, tile: ThemeColour) -> ThemeColour {
    let active_contrast = contrast_ratio(colour, tile);
    for eighths in [3, 2, 1, 0] {
        let candidate = reference_at_share(colour, tile, eighths);
        if contrast_ratio(candidate, tile) < active_contrast {
            return candidate;
        }
    }
    colour
}

fn grey(level: u8) -> ThemeColour {
    ThemeColour::new(level, level, level)
}

#[test]
fn every_pair_of_channel_values_mutes_as_the_reference_says() {
    for tile in 0..=u8::MAX {
        for active in 0..=u8::MAX {
            // Each channel of the outline and the text gets a different
            // value, so a channel swapped or skipped is seen.
            let colours = TrayIconColours {
                panel_fill: ThemeColour::new(tile, tile.wrapping_add(85), tile.wrapping_add(170)),
                outline_colour: ThemeColour::new(active, active.wrapping_add(85), active),
                primary_text: ThemeColour::new(active.wrapping_add(170), active, active),
            };
            let muted = colours.for_state(TrayIconState::Muted);
            assert_eq!(muted.panel_fill, colours.panel_fill);
            assert_eq!(
                muted.outline_colour,
                reference_muted(colours.outline_colour, colours.panel_fill),
                "outline, tile {tile}, active {active}"
            );
            assert_eq!(
                muted.primary_text,
                reference_muted(colours.primary_text, colours.panel_fill),
                "text, tile {tile}, active {active}"
            );
        }
    }
}

fn packed(packed_value: u32) -> ThemeColour {
    ThemeColour::from_packed_rgb(packed_value).expect("24 bits")
}

/// Mixed themes found by a seeded search, one for each way the rule ends:
/// tile, active colour, the share it keeps (none meaning the colour is kept
/// as it is), and the colour the reference gives, worked by hand from the
/// rule so the reference itself is checked too.
#[test]
fn adversarial_mixed_themes_take_each_share_the_rule_allows() {
    for (tile, active, share, expected) in [
        (0x00a5_4dca, 0x0018_2530, "three eighths", 0x0070_3e90),
        (0x0048_86b8, 0x0043_8f39, "two eighths", 0x0047_8898),
        (0x00a5_7d11, 0x009e_6fb6, "one eighth", 0x00a4_7b26),
        (0x003f_721f, 0x00cb_1971, "one step", 0x0040_7120),
        (0x007c_9617, 0x00eb_5e50, "kept", 0x00eb_5e50),
    ] {
        let (tile, active, expected) = (packed(tile), packed(active), packed(expected));
        assert_eq!(
            reference_muted(active, tile),
            expected,
            "reference, {share}"
        );
        let colours = TrayIconColours {
            panel_fill: tile,
            outline_colour: active,
            primary_text: active,
        };
        let muted = colours.for_state(TrayIconState::Muted);
        assert_eq!(muted.primary_text, expected, "text, {share}");
        assert_eq!(muted.outline_colour, expected, "outline, {share}");
    }
}

proptest! {
    /// Any theme: the crate agrees with the reference, every muted channel
    /// lies between the tile's and the active one, the contrast never rises
    /// and falls strictly unless the colour is kept, and a colour differing
    /// from the tile still differs once muted.
    #[test]
    fn any_theme_mutes_as_the_reference_says_and_never_stands_out_more(
        tile in any_colour(),
        outline in any_colour(),
        text in any_colour(),
    ) {
        let colours = TrayIconColours { panel_fill: tile, outline_colour: outline, primary_text: text };
        let muted = colours.for_state(TrayIconState::Muted);
        prop_assert_eq!(muted.panel_fill, tile);
        for (active, dimmed) in [(outline, muted.outline_colour), (text, muted.primary_text)] {
            prop_assert_eq!(dimmed, reference_muted(active, tile));
            for (dimmed_channel, tile_channel, active_channel) in [
                (dimmed.red, tile.red, active.red),
                (dimmed.green, tile.green, active.green),
                (dimmed.blue, tile.blue, active.blue),
            ] {
                prop_assert!(
                    tile_channel.min(active_channel) <= dimmed_channel
                        && dimmed_channel <= tile_channel.max(active_channel)
                );
            }
            let active_contrast = contrast_ratio(active, tile);
            let muted_contrast = contrast_ratio(dimmed, tile);
            prop_assert!(dimmed == active || muted_contrast < active_contrast);
            prop_assert_eq!(dimmed == tile, active == tile);
        }
    }
}

#[test]
fn the_kept_distance_is_three_eighths_to_the_nearest_step_or_one_step() {
    for tile in 0..=u8::MAX {
        for active in 0..=u8::MAX {
            let colours = TrayIconColours {
                panel_fill: grey(tile),
                outline_colour: grey(tile),
                primary_text: grey(active),
            };
            let muted = colours.for_state(TrayIconState::Muted).primary_text.red;
            let distance = f64::from(active) - f64::from(tile);
            let kept = f64::from(muted) - f64::from(tile);
            let exact = distance * 3.0 / 8.0;
            if active == tile {
                assert_eq!(muted, tile, "the same colour as the tile stays the tile");
            } else if exact.abs() < 0.5 {
                assert!(
                    (kept - distance.signum()).abs() < f64::EPSILON,
                    "tile {tile}, active {active}: kept {kept}, one step expected"
                );
            } else {
                assert!(
                    (kept - exact).abs() <= 0.5,
                    "tile {tile}, active {active}: kept {kept}, exact {exact}"
                );
                assert!(
                    kept.abs() <= distance.abs(),
                    "tile {tile}, active {active}: moved past the active colour"
                );
            }
        }
    }
}

#[test]
fn the_rendered_muted_icon_uses_exactly_the_muted_colours_where_pixels_are_whole() {
    let colours = thyme_colours();
    let expected_outline = reference_muted(colours.outline_colour, colours.panel_fill);
    let expected_text = reference_muted(colours.primary_text, colours.panel_fill);
    for size_pixels in MINIMUM_TRAY_ICON_PIXELS..=MAXIMUM_TRAY_ICON_PIXELS {
        let size = TrayIconSize::new(size_pixels).expect("in range");
        let image = render_tray_icon(size, &colours, TrayIconState::Muted);
        let mut seen_outline = false;
        let mut seen_text = false;
        for row in 0..size_pixels {
            for column in 0..size_pixels {
                let pixel = pixel_at(&image, column, row);
                seen_outline |= pixel == opaque(expected_outline);
                seen_text |= pixel == opaque(expected_text);
                assert_ne!(
                    pixel,
                    opaque(colours.primary_text),
                    "{size_pixels}: an active text pixel in the muted icon"
                );
                assert_ne!(
                    pixel,
                    opaque(colours.outline_colour),
                    "{size_pixels}: an active outline pixel in the muted icon"
                );
            }
        }
        assert!(
            seen_outline && seen_text,
            "{size_pixels}: muted colours not drawn"
        );
    }
}

proptest! {
    /// Where the text is at least as light as the tile in every channel, or
    /// at least as dark, as every built in theme is, muting never raises the
    /// contrast and never removes it.
    #[test]
    fn a_theme_lighter_or_darker_in_every_channel_mutes_to_no_more_contrast(
        one in any_colour(),
        other in any_colour(),
        text_is_lighter in any::<bool>(),
    ) {
        // Made so, since three pairs in four drawn at random are neither.
        let of_each_channel = |choose: fn(u8, u8) -> u8| ThemeColour::new(
            choose(one.red, other.red),
            choose(one.green, other.green),
            choose(one.blue, other.blue),
        );
        let (darkest, lightest) = (of_each_channel(u8::min), of_each_channel(u8::max));
        let (tile, text) = if text_is_lighter { (darkest, lightest) } else { (lightest, darkest) };
        let colours = TrayIconColours { panel_fill: tile, outline_colour: text, primary_text: text };
        let muted = colours.for_state(TrayIconState::Muted).primary_text;
        let active_contrast = contrast_ratio(text, tile);
        let muted_contrast = contrast_ratio(muted, tile);
        prop_assert!(muted_contrast <= active_contrast + 1e-12);
        prop_assert_eq!(muted == tile, text == tile);
    }
}

/// The two themes that showed a plain three eighths raising the contrast,
/// before the rule reduced the share for them: magenta text on a green tile
/// rose from 2.29 to 2.31, and text `#009628` on a tile of `#ff0413` from
/// 1.02 to 1.69. Muted, both now stand out less.
#[test]
fn muting_never_raises_the_contrast_of_any_theme() {
    for (tile, text) in [
        (ThemeColour::new(0, 255, 0), ThemeColour::new(255, 0, 255)),
        (ThemeColour::new(255, 4, 19), ThemeColour::new(0, 150, 43)),
    ] {
        let colours = TrayIconColours {
            panel_fill: tile,
            outline_colour: text,
            primary_text: text,
        };
        let muted = colours.for_state(TrayIconState::Muted).primary_text;
        let active_contrast = contrast_ratio(text, tile);
        let muted_contrast = contrast_ratio(muted, tile);
        assert!(
            muted_contrast <= active_contrast,
            "text {text:?} on {tile:?}: muted {muted_contrast:.3} above active {active_contrast:.3}"
        );
    }
}

#[test]
fn the_extremes_render_without_fault_and_mute_to_themselves() {
    let extremes = [
        (
            "glyph equal to the fill",
            grey(0x40),
            grey(0xc0),
            grey(0x40),
        ),
        ("black on black", grey(0), grey(0), grey(0)),
        ("white on white", grey(255), grey(255), grey(255)),
        ("white on black", grey(0), grey(255), grey(255)),
        ("black on white", grey(255), grey(0), grey(0)),
    ];
    for (name, tile, outline, text) in extremes {
        let colours = TrayIconColours {
            panel_fill: tile,
            outline_colour: outline,
            primary_text: text,
        };
        let muted = colours.for_state(TrayIconState::Muted);
        assert_eq!(muted.primary_text == tile, text == tile, "{name}");
        assert_eq!(muted.outline_colour == tile, outline == tile, "{name}");
        for size_pixels in [8, 16, 255, 256] {
            let size = TrayIconSize::new(size_pixels).expect("in range");
            for state in [TrayIconState::Active, TrayIconState::Muted] {
                let image = render_tray_icon(size, &colours, state);
                let middle = size_pixels / 2;
                let pixel = pixel_at(&image, middle - 2, middle);
                assert_eq!(pixel.alpha, 255, "{name} {size_pixels}");
                if text == tile {
                    assert_eq!(pixel, opaque(tile), "{name} {size_pixels}: the glyph shows");
                }
            }
        }
    }
}

#[test]
fn the_muted_template_mask_keeps_three_eighths_of_the_glyph_coverage_exactly() {
    for size_pixels in MINIMUM_TRAY_ICON_PIXELS..=MAXIMUM_TRAY_ICON_PIXELS {
        let size = TrayIconSize::new(size_pixels).expect("in range");
        let active = render_template_mask(size, TrayIconState::Active);
        let muted = render_template_mask(size, TrayIconState::Muted);
        let active_pixels = active.pixels().as_chunks::<BYTES_PER_PIXEL>().0;
        let muted_pixels = muted.pixels().as_chunks::<BYTES_PER_PIXEL>().0;
        for (active_pixel, muted_pixel) in active_pixels.iter().zip(muted_pixels) {
            // Active alpha is a whole number of sixteenths of 255, rounded;
            // recover the sixteenths and keep three eighths, rounded once.
            let sixteenths = (u32::from(active_pixel[3]) * 16 + 127) / 255;
            let expected = (sixteenths * 255 * 3 * 2 + 128) / 256;
            assert_eq!(
                u32::from(muted_pixel[3]),
                expected,
                "{size_pixels}: active alpha {}",
                active_pixel[3]
            );
            assert_eq!(muted_pixel[..3], [0, 0, 0]);
        }
    }
}
