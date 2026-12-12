//! The interrobang's straight strokes sit on whole pixels, so they stay sharp
//! at the menu bar's sizes rather than smearing across two columns.

use std::ops::Range;

use tfii_tray_icon::{
    InterrobangGeometry, ThemeColour, TrayIconImage, TrayIconSize, TrayIconState, render_tray_icon,
};

use crate::support::{GOLDEN_SIZES, opaque, pixel_at, thyme_colours};
use tfii_tray_icon::{MAXIMUM_TRAY_ICON_PIXELS, MINIMUM_TRAY_ICON_PIXELS, render_template_mask};

/// Asserts that every pixel in `rows` of the stem's columns is exactly
/// `colour`, fully covered, with no blend from a neighbour.
fn assert_stem_columns_exactly(
    image: &TrayIconImage,
    geometry: InterrobangGeometry,
    rows: Range<u32>,
    colour: ThemeColour,
    part: &str,
) {
    let size_pixels = image.size().pixels();
    for row in rows {
        for column in geometry.stem_columns() {
            assert_eq!(
                pixel_at(image, column, row),
                opaque(colour),
                "{size_pixels}: {part} ({column}, {row})"
            );
        }
    }
}

fn thyme_icon(size_pixels: u32) -> (TrayIconImage, InterrobangGeometry) {
    let size = TrayIconSize::new(size_pixels).expect("in range");
    let image = render_tray_icon(size, &thyme_colours(), TrayIconState::Active);
    (image, InterrobangGeometry::for_size(size))
}

#[test]
fn at_sixteen_pixels_the_stem_is_two_whole_columns_fully_covered() {
    let (image, geometry) = thyme_icon(16);
    assert_eq!(geometry.stroke_pixels(), 2);
    assert_eq!(geometry.stem_columns().len(), 2);
    let primary_text = thyme_colours().primary_text;
    assert_stem_columns_exactly(&image, geometry, geometry.stem_rows(), primary_text, "stem");
}

#[test]
fn below_the_hook_the_stem_has_clean_edges_at_every_golden_size() {
    let colours = thyme_colours();
    for size_pixels in GOLDEN_SIZES {
        let (image, geometry) = thyme_icon(size_pixels);
        let free_rows = geometry.free_stem_rows();
        assert!(!free_rows.is_empty(), "{size_pixels}: no free stem");
        assert_stem_columns_exactly(
            &image,
            geometry,
            free_rows.clone(),
            colours.primary_text,
            "free stem",
        );
        let columns = geometry.stem_columns();
        for row in free_rows {
            for beside in [columns.start - 1, columns.end] {
                assert_eq!(
                    pixel_at(&image, beside, row),
                    opaque(colours.panel_fill),
                    "{size_pixels}: beside the stem ({beside}, {row})"
                );
            }
        }
    }
}

#[test]
fn the_dot_is_a_whole_pixel_square_below_the_stem_after_a_clear_gap() {
    let colours = thyme_colours();
    for size_pixels in GOLDEN_SIZES {
        let (image, geometry) = thyme_icon(size_pixels);
        let dot_rows = geometry.dot_rows();
        assert_eq!(dot_rows.len(), geometry.stem_columns().len());
        let gap_rows = geometry.stem_rows().end..dot_rows.start;
        assert!(!gap_rows.is_empty(), "{size_pixels}: no gap");
        assert_stem_columns_exactly(&image, geometry, dot_rows, colours.primary_text, "dot");
        assert_stem_columns_exactly(&image, geometry, gap_rows, colours.panel_fill, "gap");
    }
}

#[test]
fn at_every_golden_size_the_bar_shows_whole_pixels_above_the_hook() {
    let colours = thyme_colours();
    for size_pixels in GOLDEN_SIZES {
        let (image, geometry) = thyme_icon(size_pixels);
        let rows = geometry.bar_above_hook_rows();
        assert!(
            !rows.is_empty(),
            "{size_pixels}: the bar does not rise above the hook"
        );
        assert_stem_columns_exactly(&image, geometry, rows.clone(), colours.primary_text, "bar");
        let columns = geometry.stem_columns();
        for row in rows {
            for beside in [columns.start - 1, columns.end] {
                assert_eq!(
                    pixel_at(&image, beside, row),
                    opaque(colours.panel_fill),
                    "{size_pixels}: beside the bar above the hook ({beside}, {row})"
                );
            }
        }
    }
}

#[test]
fn at_every_golden_size_the_left_counter_stays_open_beside_the_bar() {
    let colours = thyme_colours();
    for size_pixels in GOLDEN_SIZES {
        let (image, geometry) = thyme_icon(size_pixels);
        let rows = geometry.open_counter_rows();
        assert!(!rows.is_empty(), "{size_pixels}: no open counter rows");
        let left_of_bar = geometry.stem_columns().start - 1;
        for row in rows {
            assert_eq!(
                pixel_at(&image, left_of_bar, row),
                opaque(colours.panel_fill),
                "{size_pixels}: the hook closes on the bar at ({left_of_bar}, {row})"
            );
        }
    }
}

/// At every size, not only the golden ones, the row over the dot holds no
/// ink at all and the dot's rows hold only the dot, so the dot never joins
/// the hook, even at 8 pixels where the hook is tallest for its room.
#[test]
fn at_every_size_the_dot_stands_alone_below_a_clear_row() {
    for size_pixels in MINIMUM_TRAY_ICON_PIXELS..=MAXIMUM_TRAY_ICON_PIXELS {
        let size = TrayIconSize::new(size_pixels).expect("in range");
        let geometry = InterrobangGeometry::for_size(size);
        let mask = render_template_mask(size, TrayIconState::Active);
        let dot_rows = geometry.dot_rows();
        let gap_rows = geometry.stem_rows().end..dot_rows.start;
        assert!(!gap_rows.is_empty(), "{size_pixels}: no gap row");
        for row in gap_rows.start..dot_rows.end {
            for column in 0..size_pixels {
                let in_dot = dot_rows.contains(&row) && geometry.stem_columns().contains(&column);
                let alpha = pixel_at(&mask, column, row).alpha;
                assert_eq!(
                    alpha,
                    if in_dot { u8::MAX } else { 0 },
                    "{size_pixels}: ({column}, {row}) beside or over the dot"
                );
            }
        }
    }
}
