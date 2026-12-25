//! The layout reads every size from the theme's tokens (WE14): changing one
//! token moves exactly what shared/theme/README.md says it places, by the
//! change times the scale, and nothing is sized by a number of the
//! renderer's own.

use rustybuzz::ttf_parser;
use tfii_drawn_panel::{
    FrameReport, NUMERIC_TOKEN_BOUNDS, PanelColour, PanelRenderer, PanelTheme, RenderedFrame,
};

use crate::support::{
    FrameFixture, built_in_themes, jetbrains_mono, pixel_at, row, tab_row, thyme_theme,
    vendored_fonts,
};

const SCALES: [f64; 2] = [1.0, 2.0];

fn three_rows_selected() -> FrameFixture {
    FrameFixture {
        query: "report".to_owned(),
        rows: vec![
            row("First", &["Window", "Preview"], Some("#e05a47")),
            row("Second", &["Window", "Preview"], Some("#e05a47")),
            row("Third", &["Window", "Preview"], Some("#e05a47")),
        ],
        selected_row: Some(0),
        ..FrameFixture::default()
    }
}

fn report_for(theme: &PanelTheme, scale: f64) -> FrameReport {
    three_rows_selected()
        .draw(&mut PanelRenderer::new(), theme, &vendored_fonts(), scale)
        .expect("a valid theme draws")
        .report
}

fn assert_close(actual: f64, expected: f64, what: &str) {
    assert!(
        (actual - expected).abs() < 1e-6,
        "{what}: {actual}, expected {expected}"
    );
}

/// The theme's font's ascender and line height, each per unit of font size.
fn font_metrics() -> (f64, f64) {
    let face = ttf_parser::Face::parse(jetbrains_mono(), 0).expect("the vendored font parses");
    let units_per_em = f64::from(face.units_per_em());
    let ascender = f64::from(face.ascender()) / units_per_em;
    let descender = f64::from(face.descender()) / units_per_em;
    (ascender, ascender - descender)
}

/// The height of a row of three lines in design units: the theme's
/// `row_pitch` and one line of the detail font, rounded up to a whole unit.
fn three_line_row_height(theme: &PanelTheme) -> f64 {
    let (_, line_height) = font_metrics();
    theme.row_pitch + (theme.detail_font_size * line_height).ceil()
}

#[test]
fn the_panel_is_as_tall_as_its_padding_query_divider_and_rows() {
    let theme = thyme_theme();
    let (_, line_height) = font_metrics();
    for scale in SCALES {
        let report = report_for(&theme, scale);
        let expected_units = theme.padding_vertical * 2.0
            + theme.query_font_size * line_height
            + theme.query_to_divider
            + theme.divider_width
            + theme.divider_to_list
            + f64::from(theme.visible_rows) * three_line_row_height(&theme);
        assert_close(report.panel.height, expected_units * scale, "panel height");
        assert_close(report.panel.width, theme.panel_width * scale, "panel width");
        assert_close(
            report.query_field.height,
            theme.query_font_size * line_height * scale,
            "query line height",
        );
    }
}

#[test]
fn the_frame_is_the_panel_and_a_margin_the_glow_reaches_across() {
    let thyme = thyme_theme();
    let no_glow = PanelTheme {
        glow_strength: 0.0,
        outline_width: 3.0,
        ..thyme
    };
    for theme in [thyme, no_glow] {
        for scale in SCALES {
            let report = report_for(&theme, scale);
            let glow_reach = if theme.glow_strength > 0.0 {
                f64::from(theme.glow_passes) * (theme.glow_radius * scale).floor().max(1.0)
            } else {
                0.0
            };
            let outline_half = (theme.outline_width * scale / 2.0).ceil();
            let margin = glow_reach.max(outline_half) + 1.0;
            assert_close(report.panel.left, margin, "panel left");
            assert_close(report.panel.top, margin, "panel top");
            assert_close(
                f64::from(report.size.width_pixels),
                (theme.panel_width * scale).ceil() + 2.0 * margin,
                "frame width",
            );
            assert_close(
                f64::from(report.size.height_pixels),
                report.panel.height.ceil() + 2.0 * margin,
                "frame height",
            );
        }
    }
}

/// Changes one token by `change` and checks how far `measure` moves.
fn assert_token_moves(
    token_name: &str,
    change: impl Fn(&mut PanelTheme),
    measure: impl Fn(&FrameReport) -> f64,
    expected_units: f64,
) {
    let base = thyme_theme();
    let mut changed = base;
    change(&mut changed);
    for scale in SCALES {
        let before = measure(&report_for(&base, scale));
        let after = measure(&report_for(&changed, scale));
        assert_close(
            after - before,
            expected_units * scale,
            &format!("{token_name} at {scale}"),
        );
    }
}

#[test]
fn panel_width_widens_the_panel_and_the_query_field() {
    assert_token_moves(
        "panel_width",
        |theme| theme.panel_width += 40.0,
        |report| report.panel.width,
        40.0,
    );
    assert_token_moves(
        "panel_width",
        |theme| theme.panel_width += 40.0,
        |report| report.query_field.width,
        40.0,
    );
}

#[test]
fn padding_horizontal_moves_the_query_and_every_row_inwards() {
    let change = |theme: &mut PanelTheme| theme.padding_horizontal += 5.0;
    assert_token_moves(
        "padding_horizontal",
        change,
        |report| report.query_field.left,
        5.0,
    );
    assert_token_moves(
        "padding_horizontal",
        change,
        |report| report.two_line_row.icon.left,
        5.0,
    );
    assert_token_moves(
        "padding_horizontal",
        change,
        |report| report.two_line_row.text_left,
        5.0,
    );
    assert_token_moves(
        "padding_horizontal",
        change,
        |report| report.result_count.left + report.result_count.width,
        -5.0,
    );
}

#[test]
fn padding_vertical_moves_the_query_down_and_adds_to_both_ends() {
    let change = |theme: &mut PanelTheme| theme.padding_vertical += 7.0;
    assert_token_moves(
        "padding_vertical",
        change,
        |report| report.query_field.top,
        7.0,
    );
    assert_token_moves(
        "padding_vertical",
        change,
        |report| report.panel.height,
        14.0,
    );
}

#[test]
fn the_gaps_and_the_divider_move_the_list_down() {
    assert_token_moves(
        "query_to_divider",
        |theme| theme.query_to_divider += 6.0,
        |report| report.list.top,
        6.0,
    );
    assert_token_moves(
        "divider_width",
        |theme| theme.divider_width += 2.0,
        |report| report.list.top,
        2.0,
    );
    assert_token_moves(
        "divider_to_list",
        |theme| theme.divider_to_list += 9.0,
        |report| report.list.top,
        9.0,
    );
}

#[test]
fn row_pitch_sizes_the_rows_and_visible_rows_the_list() {
    let base = thyme_theme();
    assert_token_moves(
        "row_pitch",
        |theme| theme.row_pitch += 4.0,
        |report| report.two_line_row.slot.height,
        4.0,
    );
    assert_token_moves(
        "row_pitch",
        |theme| theme.row_pitch += 4.0,
        |report| report.three_line_row.slot.height,
        4.0,
    );
    assert_token_moves(
        "row_pitch",
        |theme| theme.row_pitch += 4.0,
        |report| report.list.height,
        4.0 * f64::from(base.visible_rows),
    );
    assert_token_moves(
        "visible_rows",
        |theme| theme.visible_rows += 1,
        |report| report.list.height,
        three_line_row_height(&base),
    );
    assert_token_moves(
        "row_pitch",
        |theme| theme.row_pitch += 4.0,
        |report| {
            let fixture = three_rows_selected();
            fixture.row_geometry(report, 1).slot.top - fixture.row_geometry(report, 0).slot.top
        },
        4.0,
    );
}

/// The pinned font's line is 1.32 times its size, so at 25 and 50 it is a
/// whole number of units, which rounding up must leave alone.
#[test]
fn a_detail_line_of_a_whole_number_of_units_is_not_rounded_up() {
    for (detail_font_size, detail_line) in [(25.0, 33.0), (50.0, 66.0)] {
        let theme = PanelTheme {
            detail_font_size,
            ..thyme_theme()
        };
        let row_height = report_for(&theme, 1.0).three_line_row.slot.height;
        assert!((row_height - theme.row_pitch - detail_line).abs() < 0.001);
    }
}

#[test]
fn the_font_sizes_size_the_query_line_the_count_and_the_title() {
    let (ascender, line_height) = font_metrics();
    assert_token_moves(
        "query_font_size",
        |theme| theme.query_font_size += 10.0,
        |report| report.query_field.height,
        10.0 * line_height,
    );
    assert_token_moves(
        "detail_font_size",
        |theme| theme.detail_font_size += 10.0,
        |report| report.result_count.height,
        10.0 * line_height,
    );
    // The title and its context line are centred in the row as one block,
    // so a larger title lowers its baseline by its ascender less half its
    // added line height.
    assert_token_moves(
        "title_font_size",
        |theme| theme.title_font_size += 10.0,
        |report| report.two_line_row.baselines.title,
        10.0 * (ascender - line_height / 2.0),
    );
}

#[test]
fn title_to_context_baseline_separates_the_two_lines_of_a_row() {
    let theme = thyme_theme();
    for scale in SCALES {
        let geometry = report_for(&theme, scale).two_line_row;
        assert_close(
            geometry.baselines.detail - geometry.baselines.title,
            theme.title_to_context_baseline * scale,
            "baseline gap",
        );
    }
    assert_token_moves(
        "title_to_context_baseline",
        |theme| theme.title_to_context_baseline += 6.0,
        |report| report.two_line_row.baselines.detail - report.two_line_row.baselines.title,
        6.0,
    );
}

#[test]
fn icon_size_and_icon_to_text_place_the_icon_and_the_text() {
    let theme = thyme_theme();
    for scale in SCALES {
        let geometry = report_for(&theme, scale).two_line_row;
        assert_close(geometry.icon.width, theme.icon_size * scale, "icon width");
        assert_close(geometry.icon.height, theme.icon_size * scale, "icon height");
        assert_close(
            geometry.text_left - geometry.icon.left,
            (theme.icon_size + theme.icon_to_text) * scale,
            "text after icon",
        );
    }
    assert_token_moves(
        "icon_to_text",
        |theme| theme.icon_to_text += 3.0,
        |report| report.two_line_row.text_left,
        3.0,
    );
}

#[test]
fn selection_inset_reaches_the_selection_beyond_the_icon_and_text() {
    let theme = thyme_theme();
    for scale in SCALES {
        let report = report_for(&theme, scale);
        let geometry = report.two_line_row;
        assert_close(
            geometry.icon.left - geometry.selection.left,
            theme.selection_inset * scale,
            "selection before the icon",
        );
        assert_close(
            geometry.selection.left + geometry.selection.width,
            report.panel.left
                + (theme.panel_width - theme.padding_horizontal + theme.selection_inset) * scale,
            "selection after the text",
        );
    }
    assert_token_moves(
        "selection_inset",
        |theme| theme.selection_inset += 2.0,
        |report| report.two_line_row.selection.width,
        4.0,
    );
}

/// The pixel just inside the top left corner of a rectangle.
fn corner_pixel(report_rect_left: f64, report_rect_top: f64) -> (u32, u32) {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "frames are small and these positions positive"
    )]
    let position = (
        report_rect_left.floor() as u32 + 1,
        report_rect_top.floor() as u32 + 1,
    );
    position
}

#[test]
fn corner_radius_and_selection_corner_radius_round_their_corners() {
    let square = PanelTheme {
        corner_radius: 0.0,
        selection_corner_radius: 0.0,
        ..thyme_theme()
    };
    let round = PanelTheme {
        corner_radius: 24.0,
        selection_corner_radius: 16.0,
        ..thyme_theme()
    };
    let draw = |theme: &PanelTheme| {
        three_rows_selected()
            .draw(&mut PanelRenderer::new(), theme, &vendored_fonts(), 1.0)
            .expect("a valid theme draws")
    };
    let square_frame = draw(&square);
    let round_frame = draw(&round);
    let panel = square_frame.report.panel;
    let (column, row) = corner_pixel(panel.left, panel.top);
    assert_ne!(
        pixel_at(&square_frame, column, row),
        pixel_at(&round_frame, column, row),
        "corner_radius did not change the panel's corner"
    );
    let selection = square_frame.report.two_line_row.selection;
    let (column, row) = corner_pixel(selection.left, selection.top);
    assert_ne!(
        pixel_at(&square_frame, column, row),
        pixel_at(&round_frame, column, row),
        "selection_corner_radius did not change the selection's corner"
    );
}

/// A line's top and bottom, from its baseline and font size in pixels.
fn line_reach(baseline: f64, size_pixels: f64) -> (f64, f64) {
    let (ascender, line_height) = font_metrics();
    let top = baseline - ascender * size_pixels;
    (top, top + line_height * size_pixels)
}

/// Checks a row's lines in every built in theme at both scales: inside the
/// row, one under the other without touching, and centred.
#[test]
fn two_and_three_lines_stand_centred_inside_their_row_and_never_overlap() {
    for (theme_name, theme) in built_in_themes() {
        for scale in SCALES {
            let report = report_for(&theme, scale);
            let what = |part: &str| format!("{theme_name} at {scale}: {part}");
            let title_size = theme.title_font_size * scale;
            let detail_size = theme.detail_font_size * scale;
            let step = (three_line_row_height(&theme) - theme.row_pitch) * scale;
            for (geometry, height, line_count) in [
                (report.two_line_row, theme.row_pitch, 2),
                (report.three_line_row, three_line_row_height(&theme), 3),
            ] {
                let slot_bottom = geometry.slot.top + geometry.slot.height;
                assert_close(geometry.slot.height, height * scale, &what("row height"));
                let title = line_reach(geometry.baselines.title, title_size);
                let detail = line_reach(geometry.baselines.detail, detail_size);
                let neighbours = line_reach(geometry.baselines.neighbours, detail_size);
                assert_close(
                    geometry.baselines.neighbours - geometry.baselines.detail,
                    step,
                    &what("neighbours' step"),
                );
                assert!(title.0 >= geometry.slot.top, "{}", what("title top"));
                assert!(title.1 <= detail.0, "{}", what("title over detail"));
                assert!(detail.1 <= neighbours.0, "{}", what("detail over next"));
                let last_bottom = if line_count == 2 {
                    detail.1
                } else {
                    neighbours.1
                };
                assert!(last_bottom <= slot_bottom, "{}", what("last line bottom"));
                // The block the lines are centred as: the title's line, the
                // gap to the detail baseline, and a step for a third line.
                let block = title.1 - title.0
                    + theme.title_to_context_baseline * scale
                    + if line_count == 3 { step } else { 0.0 };
                assert_close(
                    title.0 - geometry.slot.top,
                    geometry.slot.height - block - (title.0 - geometry.slot.top),
                    &what("room above and below"),
                );
                assert_close(
                    geometry.icon.top - geometry.slot.top,
                    slot_bottom - geometry.icon.top - geometry.icon.height,
                    &what("icon centred"),
                );
                assert!(geometry.selection.top >= geometry.slot.top);
                assert!(geometry.selection.top + geometry.selection.height <= slot_bottom);
            }
        }
    }
}

/// Between the last line of a row and the title of the next there is one
/// gap, whichever of the two rows have neighbours, so rows look evenly
/// spaced (T37).
#[test]
fn the_gap_between_any_two_rows_is_the_same() {
    for (theme_name, theme) in built_in_themes() {
        for scale in SCALES {
            let fixture = FrameFixture {
                rows: ["", "", "← A", "→ B", ""]
                    .iter()
                    .map(|neighbours| tab_row("Row", "2 of 9", neighbours, "#ff9500"))
                    .collect(),
                ..FrameFixture::default()
            };
            let report = fixture
                .draw(&mut PanelRenderer::new(), &theme, &vendored_fonts(), scale)
                .expect("five rows draw")
                .report;
            assert_eq!(report.visible_row_count, 5, "{theme_name}");
            let gaps: Vec<f64> = (0..4)
                .map(|index| {
                    let above = fixture.row_geometry(&report, index).baselines;
                    let last_baseline = if fixture.rows[index].neighbours.is_empty() {
                        above.detail
                    } else {
                        above.neighbours
                    };
                    fixture.row_geometry(&report, index + 1).baselines.title - last_baseline
                })
                .collect();
            for gap in &gaps {
                assert_close(*gap, gaps[0], &format!("{theme_name} at {scale}: {gaps:?}"));
            }
        }
    }
}

/// Whatever sizes a theme takes within the schema's bounds, three lines have
/// exactly the room in their row that two have in theirs, so a theme whose
/// rows hold two lines holds three.
#[test]
fn three_lines_have_the_room_two_lines_have_at_every_extreme_of_the_schema() {
    let extremes = |token: &str| {
        let bound = NUMERIC_TOKEN_BOUNDS
            .iter()
            .find(|bound| bound.token == token)
            .expect("a numeric token");
        [bound.minimum, bound.maximum]
    };
    for title_font_size in extremes("title_font_size") {
        for detail_font_size in extremes("detail_font_size") {
            for row_pitch in extremes("row_pitch") {
                for title_to_context_baseline in extremes("title_to_context_baseline") {
                    let theme = PanelTheme {
                        title_font_size,
                        detail_font_size,
                        row_pitch,
                        title_to_context_baseline,
                        ..thyme_theme()
                    };
                    let geometry = report_for(&theme, 1.0).three_line_row;
                    let (_, line_height) = font_metrics();
                    let room_before =
                        (row_pitch - title_font_size * line_height - title_to_context_baseline)
                            / 2.0;
                    let title = line_reach(geometry.baselines.title, title_font_size);
                    let detail = line_reach(geometry.baselines.detail, detail_font_size);
                    let neighbours = line_reach(geometry.baselines.neighbours, detail_font_size);
                    assert_close(title.0 - geometry.slot.top, room_before, "room above");
                    let detail_bottom_before = room_before + detail.1 - title.0;
                    assert!(
                        neighbours.1 - geometry.slot.top - (geometry.slot.height - row_pitch)
                            <= detail_bottom_before + 1e-6,
                        "the third line stands lower in its room than the second did"
                    );
                    assert!(detail.1 <= neighbours.0 + 1e-6, "the lines overlap");
                }
            }
        }
    }
}

/// How many pixels differ between two frames within each of the bands of
/// `bands`, each a top and a bottom, and outside them all.
fn differing_pixels(
    first: &RenderedFrame,
    second: &RenderedFrame,
    bands: &[(f64, f64)],
) -> Vec<usize> {
    let width = usize::try_from(first.report.size.width_pixels).expect("a small frame");
    let mut counts = vec![0; bands.len() + 1];
    for (index, (one, other)) in first
        .pixels
        .as_chunks::<4>()
        .0
        .iter()
        .zip(second.pixels.as_chunks::<4>().0)
        .enumerate()
    {
        if one != other {
            let line = f64::from(u32::try_from(index / width).expect("a small frame"));
            let band = bands
                .iter()
                .position(|(top, bottom)| line >= top.floor() && line < bottom.ceil())
                .unwrap_or(bands.len());
            counts[band] += 1;
        }
    }
    counts
}

/// The neighbours' line is drawn, in its own place, in the detail line's
/// colour: secondary, dim when unavailable, the selection's when selected.
#[test]
fn the_neighbours_line_is_drawn_under_the_detail_line_in_its_colours() {
    let theme = PanelTheme {
        secondary_text: PanelColour::new(0, 255, 0),
        dim_text: PanelColour::new(0, 0, 255),
        selection_text: PanelColour::new(255, 0, 0),
        ..thyme_theme()
    };
    let neighbours = "← ██ · → ██";
    for (selected_row, unavailable, expected) in [
        (None, false, theme.secondary_text),
        (None, true, theme.dim_text),
        (Some(0), false, theme.selection_text),
        (Some(0), true, theme.selection_text),
    ] {
        for scale in SCALES {
            // A row whose third line is one unseen space differs from the
            // whole one by that line's ink alone.
            let [with, without] = [neighbours, " "].map(|neighbours| {
                let mut tab = tab_row("Inbox", "2 of 3", neighbours, "#ff9500");
                tab.unavailable = unavailable;
                FrameFixture {
                    rows: vec![tab],
                    selected_row,
                    ..FrameFixture::default()
                }
                .draw(&mut PanelRenderer::new(), &theme, &vendored_fonts(), scale)
                .expect("a tab's row draws")
            });
            assert_eq!(with.report.missing_glyphs, 0);
            let geometry = with.report.three_line_row;
            let band = line_reach(
                geometry.baselines.neighbours.round(),
                theme.detail_font_size * scale,
            );
            let counts = differing_pixels(&with, &without, &[band]);
            assert!(counts[0] > 100, "only {} pixels were drawn", counts[0]);
            assert_eq!(counts[1], 0, "the line drew outside its place");
            let ink = [expected.blue, expected.green, expected.red, u8::MAX];
            assert!(
                with.pixels
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .zip(without.pixels.as_chunks::<4>().0)
                    .any(|(drawn, empty)| drawn != empty && *drawn == ink),
                "no pixel of the line is {expected:?}"
            );
        }
    }
}

/// With rows of two and three lines mixed, every selection from the first
/// row down to the last and back up is drawn whole inside the list, under
/// the notices, and the rows drawn stand one under the other.
#[test]
fn scrolling_through_mixed_rows_keeps_the_selected_row_whole() {
    let theme = thyme_theme();
    let row_count = 14;
    let mut fixture = FrameFixture {
        rows: (0..row_count)
            .map(|index| {
                let neighbours = if index % 3 == 0 { "" } else { "← A · → B" };
                tab_row(&format!("Tab {index}"), "2 of 9", neighbours, "#ff9500")
            })
            .collect(),
        ..FrameFixture::default()
    };
    let mut renderer = PanelRenderer::new();
    for notices in [vec![], vec!["A notice".to_owned()]] {
        fixture.notices.clone_from(&notices);
        fixture.scroll_anchor_row = 0;
        for selected in (0..row_count).chain((0..row_count).rev()) {
            fixture.selected_row = Some(selected);
            let report = fixture
                .draw(&mut renderer, &theme, &vendored_fonts(), 1.0)
                .expect("a list of tabs draws")
                .report;
            fixture.scroll_anchor_row = report.first_visible_row;
            let mut next_top =
                report.list.top + f64::from(report.notice_slots) * three_line_row_height(&theme);
            for index in 0..report.visible_row_count {
                let slot = fixture.row_geometry(&report, index).slot;
                assert_close(slot.top, next_top, "a row under the one before");
                next_top = slot.top + slot.height;
            }
            assert!(next_top <= report.list.top + report.list.height + 1e-6);
            let shown =
                report.first_visible_row..report.first_visible_row + report.visible_row_count;
            assert!(shown.contains(&selected), "{selected} is not in {shown:?}");
        }
        assert_eq!(fixture.scroll_anchor_row, 0, "back at the top");
    }
}
