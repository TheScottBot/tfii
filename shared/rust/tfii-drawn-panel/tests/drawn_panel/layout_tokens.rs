//! The layout reads every size from the theme's tokens (WE14): changing one
//! token moves exactly what shared/theme/README.md says it places, by the
//! change times the scale, and nothing is sized by a number of the
//! renderer's own.

use rustybuzz::ttf_parser;
use tfii_drawn_panel::{FrameReport, PanelRenderer, PanelTheme};

use crate::support::{FrameFixture, jetbrains_mono, pixel_at, row, thyme_theme, vendored_fonts};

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
            + f64::from(theme.visible_rows) * theme.row_pitch;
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
        |report| report.slot_zero_row.icon.left,
        5.0,
    );
    assert_token_moves(
        "padding_horizontal",
        change,
        |report| report.slot_zero_row.text_left,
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
fn row_pitch_and_visible_rows_size_the_list() {
    let base = thyme_theme();
    assert_token_moves(
        "row_pitch",
        |theme| theme.row_pitch += 4.0,
        |report| report.row_pitch_pixels,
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
        base.row_pitch,
    );
    assert_token_moves(
        "row_pitch",
        |theme| theme.row_pitch += 4.0,
        |report| report.row_geometry(1).slot.top - report.row_geometry(0).slot.top,
        4.0,
    );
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
        |report| report.slot_zero_row.title_baseline,
        10.0 * (ascender - line_height / 2.0),
    );
}

#[test]
fn title_to_context_baseline_separates_the_two_lines_of_a_row() {
    let theme = thyme_theme();
    for scale in SCALES {
        let geometry = report_for(&theme, scale).slot_zero_row;
        assert_close(
            geometry.detail_baseline - geometry.title_baseline,
            theme.title_to_context_baseline * scale,
            "baseline gap",
        );
    }
    assert_token_moves(
        "title_to_context_baseline",
        |theme| theme.title_to_context_baseline += 6.0,
        |report| report.slot_zero_row.detail_baseline - report.slot_zero_row.title_baseline,
        6.0,
    );
}

#[test]
fn icon_size_and_icon_to_text_place_the_icon_and_the_text() {
    let theme = thyme_theme();
    for scale in SCALES {
        let geometry = report_for(&theme, scale).slot_zero_row;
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
        |report| report.slot_zero_row.text_left,
        3.0,
    );
}

#[test]
fn selection_inset_reaches_the_selection_beyond_the_icon_and_text() {
    let theme = thyme_theme();
    for scale in SCALES {
        let report = report_for(&theme, scale);
        let geometry = report.slot_zero_row;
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
        |report| report.slot_zero_row.selection.width,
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
    let selection = square_frame.report.slot_zero_row.selection;
    let (column, row) = corner_pixel(selection.left, selection.top);
    assert_ne!(
        pixel_at(&square_frame, column, row),
        pixel_at(&round_frame, column, row),
        "selection_corner_radius did not change the selection's corner"
    );
}
