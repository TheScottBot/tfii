//! Golden images of whole frames (WE14): every state the view model can be
//! in, at 100% and 200%, in every built in theme, within one step per
//! channel; and a planted change of any one colour token is caught.

use tfii_drawn_panel::{PanelColour, PanelRenderer, PanelTheme};

use crate::support::{
    CONTRAST_STATES, FrameFixture, GOLDEN_SCALES, built_in_themes, check_against_golden,
    compare_with_golden, contrast_themes, golden_states, thyme_theme, vendored_fonts,
};

/// Each of the states named, drawn in each theme at 100% and 200%, against
/// its golden image: the mismatches.
fn golden_mismatches(
    themes: Vec<(&'static str, PanelTheme)>,
    wanted: impl Fn(&str) -> bool,
) -> Vec<String> {
    let fonts = vendored_fonts();
    let mut renderer = PanelRenderer::new();
    let mut mismatches = Vec::new();
    for (theme_name, theme) in themes {
        for (state_name, fixture) in golden_states() {
            if !wanted(state_name) {
                continue;
            }
            for (scale, scale_name) in GOLDEN_SCALES {
                let golden_name = format!("{theme_name}_{state_name}_{scale_name}");
                let drawn_frame = fixture
                    .draw(&mut renderer, &theme, &fonts, scale)
                    .unwrap_or_else(|refusal| panic!("{golden_name} was refused: {refusal}"));
                if let Err(mismatch) = check_against_golden(&golden_name, &drawn_frame) {
                    mismatches.push(mismatch);
                }
            }
        }
    }
    mismatches
}

#[test]
fn every_state_in_every_built_in_theme_matches_its_golden_image_at_100_and_200_percent() {
    let mismatches = golden_mismatches(built_in_themes(), |_| true);
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n"));
}

/// The overflowing notices fixture truly overflows in every built in theme
/// at 100% and 200%: the notices fill every slot, the last line shown ends
/// in an ellipsis, and every row is pushed out of the list.
#[test]
fn the_overflowing_notices_fill_the_list_and_push_every_row_out() {
    let fonts = vendored_fonts();
    let mut renderer = PanelRenderer::new();
    let (_, fixture) = golden_states()
        .into_iter()
        .find(|(state_name, _)| *state_name == "notices_overflowing")
        .expect("the golden states include overflowing notices");
    for (theme_name, theme) in built_in_themes() {
        for (scale, scale_name) in GOLDEN_SCALES {
            let report = fixture
                .draw(&mut renderer, &theme, &fonts, scale)
                .unwrap_or_else(|refusal| panic!("{theme_name} {scale_name}: {refusal}"))
                .report;
            assert!(report.notices_cut, "{theme_name} {scale_name}: not cut");
            assert_eq!(
                report.notice_slots, theme.visible_rows,
                "{theme_name} {scale_name}: the notices leave slots free"
            );
            assert_eq!(
                report.visible_row_count, 0,
                "{theme_name} {scale_name}: a row is still drawn"
            );
        }
    }
}

/// Notices cut where one notice ends and the next would begin still show
/// the cut: the last line shown ends in an ellipsis, so the frame differs
/// from one holding only the notices that fit.
#[test]
fn notices_cut_between_two_notices_end_the_last_line_shown_in_an_ellipsis() {
    let fonts = vendored_fonts();
    let mut renderer = PanelRenderer::new();
    let one_line_notices = |count: usize| FrameFixture {
        notices: (1..=count)
            .map(|number| format!("Notice {number}"))
            .collect(),
        ..FrameFixture::default()
    };
    for (theme_name, theme) in built_in_themes() {
        let slot_count = usize::try_from(theme.visible_rows).expect("a small count");
        let mut draw_report_and_pixels = |count: usize| {
            one_line_notices(count)
                .draw(&mut renderer, &theme, &fonts, 1.0)
                .unwrap_or_else(|refusal| panic!("{theme_name}: {refusal}"))
        };
        let fitting = draw_report_and_pixels(slot_count);
        let overflowing = draw_report_and_pixels(slot_count + 1);
        assert!(
            !fitting.report.notices_cut,
            "{theme_name}: cut when they fit"
        );
        assert!(overflowing.report.notices_cut, "{theme_name}: not cut");
        assert!(
            fitting.pixels != overflowing.pixels,
            "{theme_name}: the cut is not shown"
        );
    }
}

/// Under increased contrast or reduced transparency, Thyme without its glow
/// and System in macOS's increased contrast colours match their golden
/// images too.
#[test]
fn the_built_in_themes_under_increased_contrast_match_their_golden_images() {
    let mismatches = golden_mismatches(contrast_themes(), |state_name| {
        CONTRAST_STATES.contains(&state_name)
    });
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n"));
}

/// Eight steps on one channel: small enough that only a comparison of every
/// pixel would see it, and well past the tolerance.
const PLANTED_STEPS: u8 = 8;

fn planted(colour: PanelColour) -> PanelColour {
    let shifted_red = if colour.red >= PLANTED_STEPS {
        colour.red - PLANTED_STEPS
    } else {
        colour.red + PLANTED_STEPS
    };
    PanelColour::new(shifted_red, colour.green, colour.blue)
}

fn colour_plantings(theme: PanelTheme) -> Vec<(&'static str, PanelTheme)> {
    vec![
        (
            "panel_fill",
            PanelTheme {
                panel_fill: planted(theme.panel_fill),
                ..theme
            },
        ),
        (
            "primary_text",
            PanelTheme {
                primary_text: planted(theme.primary_text),
                ..theme
            },
        ),
        (
            "secondary_text",
            PanelTheme {
                secondary_text: planted(theme.secondary_text),
                ..theme
            },
        ),
        (
            "dim_text",
            PanelTheme {
                dim_text: planted(theme.dim_text),
                ..theme
            },
        ),
        (
            "divider_colour",
            PanelTheme {
                divider_colour: planted(theme.divider_colour),
                ..theme
            },
        ),
        (
            "selection_fill",
            PanelTheme {
                selection_fill: planted(theme.selection_fill),
                ..theme
            },
        ),
        (
            "selection_text",
            PanelTheme {
                selection_text: planted(theme.selection_text),
                ..theme
            },
        ),
        (
            "outline_colour",
            PanelTheme {
                outline_colour: planted(theme.outline_colour),
                ..theme
            },
        ),
        (
            "glow_colour",
            PanelTheme {
                glow_colour: planted(theme.glow_colour),
                ..theme
            },
        ),
    ]
}

#[test]
fn a_planted_change_of_any_one_colour_token_fails_the_golden_comparison() {
    let fonts = vendored_fonts();
    let mut renderer = PanelRenderer::new();
    // The unplanted theme must match first, so a missing or stale golden
    // image is never taken for a caught change.
    for (state_name, fixture) in golden_states() {
        let drawn_frame = fixture
            .draw(&mut renderer, &thyme_theme(), &fonts, 1.0)
            .expect("every golden state draws");
        if let Err(mismatch) = compare_with_golden(&format!("thyme_{state_name}_100"), &drawn_frame)
        {
            panic!("the unplanted theme does not match: {mismatch}");
        }
    }
    for (token_name, planted_theme) in colour_plantings(thyme_theme()) {
        let caught = golden_states().iter().any(|(state_name, fixture)| {
            let drawn_frame = fixture
                .draw(&mut renderer, &planted_theme, &fonts, 1.0)
                .expect("a planted colour is still a valid theme");
            compare_with_golden(&format!("thyme_{state_name}_100"), &drawn_frame).is_err()
        });
        assert!(
            caught,
            "a planted change of {token_name} passed every Thyme golden image"
        );
    }
}

#[test]
fn a_renderer_that_drew_other_frames_draws_each_frame_as_a_fresh_one_does() {
    let fonts = vendored_fonts();
    let mut reused = PanelRenderer::new();
    for (theme_name, theme) in built_in_themes() {
        for (state_name, fixture) in golden_states() {
            for (scale, _) in GOLDEN_SCALES {
                let from_reused = fixture
                    .draw(&mut reused, &theme, &fonts, scale)
                    .expect("every golden state draws");
                let from_fresh = fixture
                    .draw(&mut PanelRenderer::new(), &theme, &fonts, scale)
                    .expect("every golden state draws");
                assert!(
                    from_reused.pixels == from_fresh.pixels,
                    "{theme_name} {state_name} at {scale} differs after other frames"
                );
            }
        }
    }
}
