//! The size bounds, and the refusals of a caller's buffer and colours: each
//! refused with its own error, never clamped or truncated (datum 0.10).

use tfii_tray_icon::{
    BYTES_PER_PIXEL, MAXIMUM_TRAY_ICON_PIXELS, MINIMUM_TRAY_ICON_PIXELS, ThemeColour,
    TrayIconError, TrayIconSize, TrayIconState, render_template_mask, render_template_mask_into,
    render_tray_icon, render_tray_icon_into,
};

use crate::support::thyme_colours;

#[test]
fn the_bounds_are_eight_and_two_hundred_and_fifty_six_pixels() {
    assert_eq!(MINIMUM_TRAY_ICON_PIXELS, 8);
    assert_eq!(MAXIMUM_TRAY_ICON_PIXELS, 256);
}

#[test]
fn sizes_outside_the_bounds_are_refused_naming_the_size() {
    for requested_pixels in [0, 7, 257, u32::MAX] {
        assert_eq!(
            TrayIconSize::new(requested_pixels),
            Err(TrayIconError::SizeOutOfRange { requested_pixels }),
        );
    }
}

#[test]
fn both_bounds_render_a_full_square_with_an_opaque_middle() {
    for size_pixels in [8, 256] {
        let size = TrayIconSize::new(size_pixels).expect("a bound is in range");
        let expected_length = usize::try_from(size_pixels * size_pixels).expect("fits") * 4;
        assert_eq!(size.buffer_length(), expected_length);
        for state in [TrayIconState::Active, TrayIconState::Muted] {
            let image = render_tray_icon(size, &thyme_colours(), state);
            assert_eq!(image.pixels().len(), expected_length);
            let middle = usize::try_from((size_pixels / 2) * size_pixels + size_pixels / 2)
                .expect("fits")
                * BYTES_PER_PIXEL;
            assert_eq!(image.pixels()[middle + 3], u8::MAX, "{size_pixels} pixels");
            let mask = render_template_mask(size, state);
            assert_eq!(mask.pixels().len(), expected_length);
        }
    }
}

#[test]
fn rendering_into_a_buffer_of_the_right_length_matches_rendering_alone() {
    let size = TrayIconSize::new(22).expect("in range");
    for state in [TrayIconState::Active, TrayIconState::Muted] {
        let mut destination = vec![0xa5; size.buffer_length()];
        render_tray_icon_into(size, &thyme_colours(), state, &mut destination)
            .expect("the length is right");
        assert_eq!(
            destination,
            render_tray_icon(size, &thyme_colours(), state).pixels()
        );
        let mut mask_destination = vec![0xa5; size.buffer_length()];
        render_template_mask_into(size, state, &mut mask_destination).expect("the length is right");
        assert_eq!(mask_destination, render_template_mask(size, state).pixels());
    }
}

#[test]
fn a_buffer_of_the_wrong_length_is_refused_and_left_untouched() {
    let size = TrayIconSize::new(16).expect("in range");
    let expected_bytes = size.buffer_length();
    for actual_bytes in [
        0,
        expected_bytes - 1,
        expected_bytes + 1,
        expected_bytes * 2,
    ] {
        let mut destination = vec![0xa5; actual_bytes];
        let refusal = TrayIconError::DestinationLengthMismatch {
            expected_bytes,
            actual_bytes,
        };
        assert_eq!(
            render_tray_icon_into(
                size,
                &thyme_colours(),
                TrayIconState::Active,
                &mut destination
            ),
            Err(refusal),
        );
        assert_eq!(
            render_template_mask_into(size, TrayIconState::Muted, &mut destination),
            Err(refusal),
        );
        assert!(destination.iter().all(|byte| *byte == 0xa5));
    }
}

#[test]
fn a_packed_colour_is_twenty_four_bits_of_red_green_and_blue() {
    assert_eq!(
        ThemeColour::from_packed_rgb(0x0012_131c),
        Ok(ThemeColour::new(0x12, 0x13, 0x1c))
    );
    assert_eq!(
        ThemeColour::from_packed_rgb(0x00ff_ffff),
        Ok(ThemeColour::new(0xff, 0xff, 0xff))
    );
    for packed_value in [0x0100_0000, 0xff12_131c, u32::MAX] {
        assert_eq!(
            ThemeColour::from_packed_rgb(packed_value),
            Err(TrayIconError::ColourOutOfRange { packed_value })
        );
    }
}

#[test]
fn every_refusal_says_what_was_refused() {
    let refusals = [
        (
            TrayIconError::SizeOutOfRange {
                requested_pixels: 257,
            },
            "257",
        ),
        (
            TrayIconError::ColourOutOfRange {
                packed_value: 0x0100_0000,
            },
            "0x1000000",
        ),
        (
            TrayIconError::DestinationLengthMismatch {
                expected_bytes: 1024,
                actual_bytes: 1023,
            },
            "1023",
        ),
    ];
    for (refusal, expected_fragment) in refusals {
        let described = refusal.to_string();
        assert!(
            described.contains(expected_fragment),
            "{described:?} does not name {expected_fragment}"
        );
    }
}
