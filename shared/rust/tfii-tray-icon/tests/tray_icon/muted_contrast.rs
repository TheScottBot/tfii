//! The muted icon is derived from the theme, so a user theme mutes as the
//! built in ones do, and its interrobang still stands apart from the tile.

use proptest::prelude::*;
use tfii_tray_icon::{
    InterrobangGeometry, MUTED_SHARE_DENOMINATOR, MUTED_SHARE_NUMERATOR, ThemeColour,
    TrayIconColours, TrayIconSize, TrayIconState, render_template_mask,
};

use crate::support::{
    GOLDEN_SIZES, any_colour, contrast_ratio, pixel_at, pixel_bytes, system_resolved_colours,
    thyme_colours,
};

fn assert_muted_glyph_is_dimmer_but_visible(theme_name: &str, colours: TrayIconColours) {
    let muted = colours.for_state(TrayIconState::Muted);
    let active_contrast = contrast_ratio(colours.primary_text, colours.panel_fill);
    let muted_contrast = contrast_ratio(muted.primary_text, muted.panel_fill);
    assert!(
        muted_contrast > 1.0,
        "{theme_name}: the muted interrobang has no contrast with the tile"
    );
    assert!(
        muted_contrast < active_contrast,
        "{theme_name}: muted {muted_contrast:.2} is not below active {active_contrast:.2}"
    );
}

#[test]
fn thyme_mutes_to_a_lower_but_real_contrast() {
    assert_muted_glyph_is_dimmer_but_visible("Thyme", thyme_colours());
}

#[test]
fn system_as_resolved_mutes_to_a_lower_but_real_contrast() {
    for (theme_name, colours) in system_resolved_colours() {
        assert_muted_glyph_is_dimmer_but_visible(theme_name, colours);
    }
}

#[test]
fn the_active_state_keeps_the_theme_colours() {
    let thyme = thyme_colours();
    assert_eq!(thyme.for_state(TrayIconState::Active), thyme);
}

#[test]
fn muting_keeps_the_tile_and_moves_the_outline_and_interrobang_towards_it() {
    let thyme = thyme_colours();
    let muted = thyme.for_state(TrayIconState::Muted);
    assert_eq!(muted.panel_fill, thyme.panel_fill);
    assert_ne!(muted.outline_colour, thyme.outline_colour);
    assert_ne!(muted.primary_text, thyme.primary_text);
}

#[test]
fn the_muted_share_is_three_eighths() {
    assert_eq!((MUTED_SHARE_NUMERATOR, MUTED_SHARE_DENOMINATOR), (3, 8));
}

fn lies_between(value: u8, first: u8, second: u8) -> bool {
    first.min(second) <= value && value <= first.max(second)
}

proptest! {
    /// Any theme, including a user's: each muted channel lies between the
    /// tile's and the active colour's, and a colour that differs from the
    /// tile still differs once muted.
    #[test]
    fn any_theme_mutes_between_its_tile_and_its_colours(
        panel_fill in any_colour(),
        outline_colour in any_colour(),
        primary_text in any_colour(),
    ) {
        let colours = TrayIconColours { panel_fill, outline_colour, primary_text };
        let muted = colours.for_state(TrayIconState::Muted);
        for (active, dimmed) in [
            (outline_colour, muted.outline_colour),
            (primary_text, muted.primary_text),
        ] {
            prop_assert!(lies_between(dimmed.red, panel_fill.red, active.red));
            prop_assert!(lies_between(dimmed.green, panel_fill.green, active.green));
            prop_assert!(lies_between(dimmed.blue, panel_fill.blue, active.blue));
            prop_assert_eq!(dimmed == panel_fill, active == panel_fill);
        }
    }
}

#[test]
fn the_muted_template_mask_is_the_active_mask_at_three_eighths() {
    for size_pixels in GOLDEN_SIZES {
        let size = TrayIconSize::new(size_pixels).expect("in range");
        let active = render_template_mask(size, TrayIconState::Active);
        let muted = render_template_mask(size, TrayIconState::Muted);
        for (active_pixel, muted_pixel) in pixel_bytes(&active).iter().zip(pixel_bytes(&muted)) {
            let expected = (u32::from(active_pixel[3]) * 3 + 4) / 8;
            assert!(
                u32::from(muted_pixel[3]).abs_diff(expected) <= 1,
                "{size_pixels}: muted alpha {} for active {}",
                muted_pixel[3],
                active_pixel[3]
            );
        }
        let geometry = InterrobangGeometry::for_size(size);
        let stem_column = geometry.stem_columns().start;
        let stem_row = geometry.stem_rows().start;
        assert!(pixel_at(&muted, stem_column, stem_row).alpha > 0);
    }
}

/// The one step rule, directly: a channel one or two steps from the tile's
/// would keep nothing at three eighths, so it keeps one step instead, and
/// the muted interrobang never becomes the tile.
#[test]
fn a_channel_close_to_the_tile_keeps_one_step_when_muted() {
    let tile = ThemeColour::new(0x40, 0x40, 0x40);
    for (text, expected) in [
        (
            ThemeColour::new(0x41, 0x40, 0x40),
            ThemeColour::new(0x41, 0x40, 0x40),
        ),
        (
            ThemeColour::new(0x40, 0x3f, 0x40),
            ThemeColour::new(0x40, 0x3f, 0x40),
        ),
        (
            ThemeColour::new(0x40, 0x40, 0x42),
            ThemeColour::new(0x40, 0x40, 0x41),
        ),
    ] {
        let colours = TrayIconColours {
            panel_fill: tile,
            outline_colour: text,
            primary_text: text,
        };
        let muted = colours.for_state(TrayIconState::Muted);
        assert_eq!(muted.primary_text, expected, "text {text:?}");
        assert_eq!(muted.outline_colour, expected, "outline {text:?}");
    }
}

/// Themes whose text is lighter than the tile in some channels and darker in
/// others: muting every channel by three eighths would raise the contrast,
/// so a smaller share is used, down to one step from the tile.
#[test]
fn mixed_themes_mute_to_a_lower_contrast_not_a_higher_one() {
    let magenta_on_green = TrayIconColours {
        panel_fill: ThemeColour::new(0, 255, 0),
        outline_colour: ThemeColour::new(255, 0, 255),
        primary_text: ThemeColour::new(255, 0, 255),
    };
    let green_on_red = TrayIconColours {
        panel_fill: ThemeColour::new(255, 4, 19),
        outline_colour: ThemeColour::new(0, 150, 43),
        primary_text: ThemeColour::new(0, 150, 43),
    };
    assert_muted_glyph_is_dimmer_but_visible("magenta on green", magenta_on_green);
    assert_muted_glyph_is_dimmer_but_visible("green on red", green_on_red);
}

proptest! {
    /// Any theme at all: muting never raises the contrast against the tile.
    #[test]
    fn muting_never_raises_contrast_for_any_theme(
        panel_fill in any_colour(),
        primary_text in any_colour(),
    ) {
        let colours = TrayIconColours { panel_fill, outline_colour: primary_text, primary_text };
        let muted = colours.for_state(TrayIconState::Muted).primary_text;
        prop_assert!(contrast_ratio(muted, panel_fill) <= contrast_ratio(primary_text, panel_fill));
        prop_assert_eq!(muted == panel_fill, primary_text == panel_fill);
    }
}
