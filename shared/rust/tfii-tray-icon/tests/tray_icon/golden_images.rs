//! Golden images at every golden size, for the Thyme theme and for the System
//! theme's template mask, active and muted, within one step per channel.

use tfii_tray_icon::{
    ThemeColour, TrayIconColours, TrayIconSize, TrayIconState, render_template_mask,
    render_tray_icon,
};

use crate::support::{
    GOLDEN_SIZES, check_against_golden, compare_with_golden, pixel_bytes, thyme_colours,
};

const STATES: [(TrayIconState, &str); 2] = [
    (TrayIconState::Active, "active"),
    (TrayIconState::Muted, "muted"),
];

fn golden_size(size_pixels: u32) -> TrayIconSize {
    TrayIconSize::new(size_pixels).expect("every golden size is in range")
}

#[test]
fn the_thyme_icon_matches_its_golden_images_active_and_muted() {
    let colours = thyme_colours();
    let mut mismatches = Vec::new();
    for size_pixels in GOLDEN_SIZES {
        for (state, state_name) in STATES {
            let image = render_tray_icon(golden_size(size_pixels), &colours, state);
            if let Err(mismatch) =
                check_against_golden(&format!("thyme_{state_name}_{size_pixels}"), &image)
            {
                mismatches.push(mismatch);
            }
        }
    }
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n"));
}

#[test]
fn the_template_mask_matches_its_golden_images_active_and_muted() {
    let mut mismatches = Vec::new();
    for size_pixels in GOLDEN_SIZES {
        for (state, state_name) in STATES {
            let image = render_template_mask(golden_size(size_pixels), state);
            if let Err(mismatch) =
                check_against_golden(&format!("template_{state_name}_{size_pixels}"), &image)
            {
                mismatches.push(mismatch);
            }
        }
    }
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n"));
}

/// Eight steps on one channel: still three once muted to three eighths, so
/// past the tolerance in both states, and small enough that only a
/// comparison of every pixel would see it.
const PLANTED_STEPS: u8 = 8;

fn planted(colour: ThemeColour) -> ThemeColour {
    let shifted_red = if colour.red >= PLANTED_STEPS {
        colour.red - PLANTED_STEPS
    } else {
        colour.red + PLANTED_STEPS
    };
    ThemeColour::new(shifted_red, colour.green, colour.blue)
}

#[test]
fn a_planted_change_of_any_one_colour_fails_the_golden_comparison() {
    let thyme = thyme_colours();
    let plantings = [
        (
            "panel_fill",
            TrayIconColours {
                panel_fill: planted(thyme.panel_fill),
                ..thyme
            },
        ),
        (
            "outline_colour",
            TrayIconColours {
                outline_colour: planted(thyme.outline_colour),
                ..thyme
            },
        ),
        (
            "primary_text",
            TrayIconColours {
                primary_text: planted(thyme.primary_text),
                ..thyme
            },
        ),
    ];
    for size_pixels in GOLDEN_SIZES {
        for (state, state_name) in STATES {
            for (token_name, colours) in plantings {
                let image = render_tray_icon(golden_size(size_pixels), &colours, state);
                let golden_name = format!("thyme_{state_name}_{size_pixels}");
                assert!(
                    compare_with_golden(&golden_name, &image).is_err(),
                    "a planted change of {token_name} passed {golden_name}"
                );
            }
        }
    }
}

#[test]
fn the_template_mask_holds_only_alpha() {
    for size_pixels in GOLDEN_SIZES {
        for (state, _) in STATES {
            let image = render_template_mask(golden_size(size_pixels), state);
            assert!(
                pixel_bytes(&image)
                    .iter()
                    .all(|pixel| pixel[..3] == [0, 0, 0]),
                "the template mask at {size_pixels} carries colour"
            );
            assert!(
                pixel_bytes(&image).iter().any(|pixel| pixel[3] > 0),
                "the template mask at {size_pixels} is empty"
            );
        }
    }
}
