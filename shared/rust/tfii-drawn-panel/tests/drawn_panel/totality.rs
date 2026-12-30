//! The renderer is total (WE14): any panel state within the bounds and any
//! valid theme draws, at any scale drawn, in bounded time and memory.

use std::time::Duration;

use proptest::prelude::*;
use tfii_drawn_panel::{
    MAXIMUM_CACHED_GLYPH_BYTES, MAXIMUM_DETAIL_BYTES, MAXIMUM_FALLBACK_FONTS,
    MAXIMUM_MARKED_TEXT_BYTES, MAXIMUM_NOTICE_BYTES, MAXIMUM_NOTICES, MAXIMUM_QUERY_BYTES,
    MAXIMUM_ROWS, MAXIMUM_SCALE, MAXIMUM_TITLE_BYTES, MINIMUM_SCALE, NUMERIC_TOKEN_BOUNDS,
    PanelColour, PanelFonts, PanelRenderer, PanelTheme,
};

use tfii_provider_contract::processor_time::with_its_processor_time;
use tfii_provider_contract::spawned_child::output_within_backstop;

use crate::support::{FrameFixture, RowFixture, thyme_theme, vendored_fonts};

/// No frame may take more of the processor's time than this to draw. Real
/// frames take milliseconds; this bound only says the work always ends,
/// measured on the largest frame any valid theme draws.
const FRAME_TIME_BOUND: Duration = Duration::from_secs(10);

/// Whether a drawing kept to [`FRAME_TIME_BOUND`]. Where its cost cannot be
/// read, that it ended is all there is to say.
fn drawn_in_bounded_time(cost: Option<Duration>) -> bool {
    cost.is_none_or(|cost| cost < FRAME_TIME_BOUND)
}

/// The limits the README states, on an Apple silicon Mac with the
/// renderer built optimised, as the workspace builds it in development:
/// any frame of a built in theme at 100% or 200%, and the first and later
/// frames of any valid theme at the largest scale. The first frame draws
/// the background, whose glow is blurred over the whole frame; later frames
/// copy it.
const BUILT_IN_THEME_FRAME_LIMIT: Duration = Duration::from_millis(100);
const ANY_THEME_FIRST_FRAME_LIMIT: Duration = Duration::from_secs(2);
const ANY_THEME_LATER_FRAME_LIMIT: Duration = Duration::from_millis(250);

/// What the Mac the README's limits are stated for does in a millisecond of
/// drawing the slowest frames, with nothing else running. The limits are
/// checked in this in place of time (T47), which on a busy Mac was up to
/// three times as long.
///
/// A frame takes the same number of instructions, to a thousandth, however
/// busy the Mac is. Work that waits on its own last result takes far more
/// time than its instructions show, so the cycles are held too.
const INSTRUCTIONS_A_MILLISECOND: u64 = 28_800_000;
const CYCLES_A_MILLISECOND: u64 = 4_700_000;

/// A busy Mac moves a program to a slower core, where the same frame took up
/// to 1.4 times the cycles; so they may pass the limit by half.
const CYCLES_ALLOWED: u64 = CYCLES_A_MILLISECOND * 3 / 2;

/// Whether the README's limits are checked here. They are stated for an
/// Apple silicon Mac and are asserted there by the pre-push checks, which
/// run on the author's Mac before every push. CI's runners are shared
/// virtual machines, which may not count instructions. So under CI (the `CI`
/// variable set), and on any host that is not an Apple silicon Mac, a frame
/// is held to `FRAME_TIME_BOUND` where its cost can be read, and elsewhere is
/// only drawn to its end, without measuring another machine against the Mac's
/// numbers.
fn stated_limits_hold_here() -> bool {
    let reference_machine = cfg!(all(target_os = "macos", target_arch = "aarch64"));
    let running_under_continuous_integration = std::env::var_os("CI").is_some();
    reference_machine && !running_under_continuous_integration
}

fn any_colour() -> impl Strategy<Value = PanelColour> {
    any::<(u8, u8, u8)>().prop_map(|(red, green, blue)| PanelColour::new(red, green, blue))
}

/// A theme with every numeric token anywhere within its bound, whole
/// numbers where the format asks for them, and any colours.
fn any_valid_theme() -> impl Strategy<Value = PanelTheme> {
    (
        proptest::collection::vec(0.0..=1.0_f64, NUMERIC_TOKEN_BOUNDS.len()),
        proptest::collection::vec(any_colour(), 9),
    )
        .prop_map(|(shares, colours)| {
            let mut theme = thyme_theme();
            for (token_bound, share) in NUMERIC_TOKEN_BOUNDS.iter().zip(shares) {
                let value =
                    token_bound.minimum + (token_bound.maximum - token_bound.minimum) * share;
                set_numeric_token(&mut theme, token_bound.token, value);
            }
            theme.panel_fill = colours[0];
            theme.primary_text = colours[1];
            theme.secondary_text = colours[2];
            theme.dim_text = colours[3];
            theme.divider_colour = colours[4];
            theme.selection_fill = colours[5];
            theme.selection_text = colours[6];
            theme.outline_colour = colours[7];
            theme.glow_colour = colours[8];
            theme
        })
}

fn whole(value: f64) -> u32 {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "whole tokens are bounded between 1 and 20"
    )]
    let rounded = value.round() as u32;
    rounded
}

pub fn set_numeric_token(theme: &mut PanelTheme, token: &str, value: f64) {
    match token {
        "outline_width" => theme.outline_width = value,
        "glow_passes" => theme.glow_passes = whole(value),
        "glow_radius" => theme.glow_radius = value,
        "glow_strength" => theme.glow_strength = value,
        "corner_radius" => theme.corner_radius = value,
        "query_font_size" => theme.query_font_size = value,
        "title_font_size" => theme.title_font_size = value,
        "detail_font_size" => theme.detail_font_size = value,
        "divider_width" => theme.divider_width = value,
        "panel_width" => theme.panel_width = value,
        "padding_horizontal" => theme.padding_horizontal = value,
        "padding_vertical" => theme.padding_vertical = value,
        "query_to_divider" => theme.query_to_divider = value,
        "divider_to_list" => theme.divider_to_list = value,
        "row_pitch" => theme.row_pitch = value,
        "title_to_context_baseline" => theme.title_to_context_baseline = value,
        "icon_size" => theme.icon_size = value,
        "icon_to_text" => theme.icon_to_text = value,
        "selection_inset" => theme.selection_inset = value,
        "selection_corner_radius" => theme.selection_corner_radius = value,
        "visible_rows" => theme.visible_rows = whole(value),
        _ => panic!("no numeric token {token}"),
    }
}

/// Text of any scalars, cut to the bound at a scalar boundary: mostly
/// short, sometimes at the bound.
fn any_text(maximum_bytes: usize) -> impl Strategy<Value = String> {
    let short = proptest::collection::vec(any::<char>(), 0..48);
    let long = proptest::collection::vec(any::<char>(), 0..=maximum_bytes);
    prop_oneof![4 => short, 1 => long].prop_map(move |characters| {
        let mut text = String::new();
        for character in characters {
            if text.len() + character.len_utf8() > maximum_bytes {
                break;
            }
            text.push(character);
        }
        text
    })
}

fn any_row() -> impl Strategy<Value = RowFixture> {
    (
        any_text(MAXIMUM_TITLE_BYTES),
        any_text(MAXIMUM_DETAIL_BYTES),
        any_text(MAXIMUM_DETAIL_BYTES),
        any::<bool>(),
        proptest::option::of(any_colour()),
    )
        .prop_map(
            |(title, detail, neighbours, unavailable, icon_colour)| RowFixture {
                title,
                detail,
                neighbours,
                unavailable,
                icon_colour,
            },
        )
}

fn any_frame() -> impl Strategy<Value = FrameFixture> {
    (
        any_text(MAXIMUM_QUERY_BYTES),
        any_text(MAXIMUM_MARKED_TEXT_BYTES),
        proptest::collection::vec(any_row(), 0..=40),
        any::<proptest::sample::Index>(),
        any::<bool>(),
        any::<proptest::sample::Index>(),
        proptest::collection::vec(any_text(MAXIMUM_NOTICE_BYTES), 0..=6),
        any::<proptest::sample::Index>(),
    )
        .prop_map(
            |(typed, marked_text, rows, selection, selects, anchor, notices, split)| {
                let selected_row =
                    (selects && !rows.is_empty()).then(|| selection.index(rows.len()));
                let scroll_anchor_row = anchor.index(rows.len() + 1);
                // The typed text, split where a word within it is marked.
                let split_at = typed
                    .char_indices()
                    .map(|(offset, _)| offset)
                    .chain([typed.len()])
                    .nth(split.index(typed.chars().count() + 1))
                    .unwrap_or(typed.len());
                let (query, query_after_marked) = typed.split_at(split_at);
                FrameFixture {
                    query: query.to_owned(),
                    marked_text,
                    query_after_marked: query_after_marked.to_owned(),
                    rows,
                    selected_row,
                    scroll_anchor_row,
                    notices,
                }
            },
        )
}

/// What a frame and the renderer may hold at most: the frame, the cached
/// background beside it, and the glyph cache's bound, as the renderer
/// states it.
fn memory_bound() -> usize {
    PanelRenderer::maximum_memory_bytes()
}

#[test]
fn the_stated_memory_bound_covers_the_frame_the_background_and_the_glyph_cache() {
    assert_eq!(
        PanelRenderer::maximum_held_bytes(),
        PanelRenderer::maximum_frame_bytes() + MAXIMUM_CACHED_GLYPH_BYTES
    );
    // While the first frame's background is drawn, the glow is blurred in a
    // working buffer of one value a pixel, as large as the frame, and a ring
    // of rows: that too is within the bound.
    assert!(
        PanelRenderer::maximum_memory_bytes()
            > PanelRenderer::maximum_frame_bytes() * 2 + PanelRenderer::maximum_held_bytes()
    );
    assert!(
        PanelRenderer::maximum_memory_bytes()
            < PanelRenderer::maximum_frame_bytes() * 3 + PanelRenderer::maximum_held_bytes()
    );
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(32))]

    #[test]
    fn any_state_and_any_valid_theme_draws_in_bounded_time_and_memory(
        theme in any_valid_theme(),
        fixture in any_frame(),
        scale in MINIMUM_SCALE..=MAXIMUM_SCALE,
    ) {
        let mut renderer = PanelRenderer::new();
        let (drawn_frame, cost) =
            with_its_processor_time(|| fixture.draw(&mut renderer, &theme, &vendored_fonts(), scale));
        let drawn_frame = drawn_frame.map_err(|refusal| {
            TestCaseError::fail(format!("a valid state was refused: {refusal}"))
        })?;
        prop_assert!(drawn_in_bounded_time(cost), "took {cost:?}");
        prop_assert_eq!(drawn_frame.pixels.len(), drawn_frame.report.size.buffer_length());
        prop_assert!(drawn_frame.pixels.len() <= PanelRenderer::maximum_frame_bytes());
        prop_assert!(renderer.held_bytes() + drawn_frame.pixels.len() <= memory_bound());
    }
}

/// The largest frame of all: every size at its maximum, at the largest
/// scale, with every text at its bound in a script the font lacks, the most
/// rows, notices and fallback fonts.
#[test]
fn the_largest_frame_of_the_largest_valid_theme_draws_within_the_bounds() {
    let mut theme = thyme_theme();
    for token_bound in NUMERIC_TOKEN_BOUNDS {
        set_numeric_token(&mut theme, token_bound.token, token_bound.maximum);
    }
    let fill = |maximum_bytes: usize| "会".repeat(maximum_bytes / "会".len());
    let rows = (0..MAXIMUM_ROWS)
        .map(|_| RowFixture {
            title: fill(MAXIMUM_TITLE_BYTES),
            detail: fill(MAXIMUM_DETAIL_BYTES),
            neighbours: fill(MAXIMUM_DETAIL_BYTES),
            unavailable: false,
            icon_colour: Some(PanelColour::new(1, 2, 3)),
        })
        .collect();
    let fixture = FrameFixture {
        query: fill(MAXIMUM_QUERY_BYTES),
        marked_text: fill(MAXIMUM_MARKED_TEXT_BYTES),
        query_after_marked: String::new(),
        rows,
        selected_row: Some(MAXIMUM_ROWS - 1),
        scroll_anchor_row: 0,
        notices: vec![fill(MAXIMUM_NOTICE_BYTES); MAXIMUM_NOTICES],
    };
    let fallbacks = vec![vendored_fonts().primary; MAXIMUM_FALLBACK_FONTS];
    let fonts = PanelFonts {
        primary: vendored_fonts().primary,
        fallbacks: &fallbacks,
    };
    let mut renderer = PanelRenderer::new();
    let (drawn_frame, cost) =
        with_its_processor_time(|| fixture.draw(&mut renderer, &theme, &fonts, MAXIMUM_SCALE));
    let drawn_frame = drawn_frame.expect("the largest valid frame draws");
    assert!(drawn_in_bounded_time(cost), "took {cost:?}");
    assert!(drawn_frame.pixels.len() <= PanelRenderer::maximum_frame_bytes());
    assert!(renderer.held_bytes() + drawn_frame.pixels.len() <= memory_bound());
}

/// Text built to be slow: a direction change at every character, a font
/// change at every character, a long word that wraps within itself, and
/// line breaks, each at the bound of its field.
fn adversarial_texts() -> Vec<(&'static str, String)> {
    vec![
        (
            "alternating directions",
            "a\u{5d0}".repeat(MAXIMUM_TITLE_BYTES / 3),
        ),
        (
            "alternating fonts",
            "a\u{6771}".repeat(MAXIMUM_TITLE_BYTES / 4),
        ),
        ("one long word", "W".repeat(MAXIMUM_TITLE_BYTES)),
        ("line breaks", "a\n".repeat(MAXIMUM_TITLE_BYTES / 2)),
        (
            "combining marks",
            format!("a{}", "\u{301}".repeat(MAXIMUM_TITLE_BYTES / 2 - 1)),
        ),
    ]
}

fn cut_to(text: &str, maximum_bytes: usize) -> String {
    let mut kept = String::new();
    for character in text.chars() {
        if kept.len() + character.len_utf8() > maximum_bytes {
            break;
        }
        kept.push(character);
    }
    kept
}

/// Every field at its bound with the text, the most rows, the last one
/// selected, and the most notices.
fn adversarial_frame(text: &str) -> FrameFixture {
    let rows = (0..MAXIMUM_ROWS)
        .map(|_| RowFixture {
            title: cut_to(text, MAXIMUM_TITLE_BYTES),
            detail: cut_to(text, MAXIMUM_DETAIL_BYTES),
            neighbours: cut_to(text, MAXIMUM_DETAIL_BYTES),
            unavailable: true,
            icon_colour: None,
        })
        .collect();
    FrameFixture {
        query: cut_to(text, MAXIMUM_QUERY_BYTES),
        marked_text: cut_to(text, MAXIMUM_MARKED_TEXT_BYTES),
        query_after_marked: String::new(),
        rows,
        selected_row: Some(MAXIMUM_ROWS - 1),
        scroll_anchor_row: MAXIMUM_ROWS,
        notices: vec![cut_to(text, MAXIMUM_NOTICE_BYTES); MAXIMUM_NOTICES],
    }
}

/// The frames built to be slow, by the limits each is held to.
#[derive(Clone, Copy, Debug)]
enum SlowFrames {
    /// Any frame of Thyme, at 100% and at 200%.
    BuiltInTheme { scale: f64 },
    /// The largest theme at the largest scale, with the most notices.
    LargestTheme,
    /// The list has room for `visible_rows` rows of three lines, so a theme
    /// with the lowest `row_pitch` and the tallest detail line, whose lines
    /// overlap, shows 180 rows of two (T37). Each of its frames has the limit
    /// of a first frame, which the README states apart.
    MostRows,
}

impl SlowFrames {
    const ALL: [Self; 4] = [
        Self::BuiltInTheme { scale: 1.0 },
        Self::BuiltInTheme { scale: 2.0 },
        Self::LargestTheme,
        Self::MostRows,
    ];

    /// The limits the README states for a first frame and a later one.
    fn limits(self) -> [Duration; 2] {
        match self {
            Self::BuiltInTheme { .. } => [BUILT_IN_THEME_FRAME_LIMIT; 2],
            Self::LargestTheme => [ANY_THEME_FIRST_FRAME_LIMIT, ANY_THEME_LATER_FRAME_LIMIT],
            Self::MostRows => [ANY_THEME_FIRST_FRAME_LIMIT; 2],
        }
    }

    fn theme_and_scale(self) -> (PanelTheme, f64) {
        let mut theme = thyme_theme();
        if let Self::BuiltInTheme { scale } = self {
            return (theme, scale);
        }
        for token_bound in NUMERIC_TOKEN_BOUNDS {
            let lowest = matches!(self, Self::MostRows) && token_bound.token == "row_pitch";
            let value = if lowest {
                token_bound.minimum
            } else {
                token_bound.maximum
            };
            set_numeric_token(&mut theme, token_bound.token, value);
        }
        (theme, MAXIMUM_SCALE)
    }

    fn frame(self, text: &str) -> FrameFixture {
        let mut fixture = adversarial_frame(text);
        if matches!(self, Self::MostRows) {
            fixture.notices.clear();
            for row in &mut fixture.rows {
                row.neighbours.clear();
            }
        }
        fixture
    }

    /// Draws the frame of `text` `times` over with one renderer, and gives
    /// what each drawing cost.
    fn draw(self, text: &str, times: usize) -> Vec<Option<Duration>> {
        let (theme, scale) = self.theme_and_scale();
        let fixture = self.frame(text);
        let mut renderer = PanelRenderer::new();
        (0..times)
            .map(|_| {
                let (drawn, cost) = with_its_processor_time(|| {
                    fixture.draw(&mut renderer, &theme, &vendored_fonts(), scale)
                });
                drawn.expect("an adversarial frame within the bounds draws");
                cost
            })
            .collect()
    }
}

/// Names one frame and how often to draw it, for `draw_one_slow_frame`.
const DRAWING: &str = "TFII_DRAWN_PANEL_DRAWING";

/// Draws what `DRAWING` names, in a program of its own, whose instructions
/// are then counted.
#[test]
#[ignore = "started by the tests of the stated limits"]
fn draw_one_slow_frame() {
    let drawing = std::env::var(DRAWING).expect("started by a test of the stated limits");
    let mut numbers = drawing
        .split(' ')
        .map(|number| number.parse::<usize>().expect("a number"));
    let mut next = || numbers.next().expect("three numbers");
    let (frames, text, times) = (next(), next(), next());
    SlowFrames::ALL[frames].draw(&adversarial_texts()[text].1, times);
}

/// The instructions and the cycles of a program that draws a slow frame
/// `times` over, all else about it being the same whatever `times` is.
fn work_to_draw(frames: usize, text: usize, times: usize) -> [u64; 2] {
    let ended = output_within_backstop(
        "a slow frame to be drawn",
        std::process::Command::new("/usr/bin/time")
            .arg("-l")
            .arg(std::env::current_exe().expect("this program"))
            .args(["--ignored", "--exact", "totality::draw_one_slow_frame"])
            .env(DRAWING, format!("{frames} {text} {times}")),
    );
    let said = String::from_utf8_lossy(&ended.stderr);
    assert!(ended.status.success(), "{said}");
    ["instructions retired", "cycles elapsed"].map(|counted| {
        said.lines()
            .find_map(|line| line.trim().strip_suffix(counted))
            .and_then(|count| count.trim().parse().ok())
            .filter(|count| *count > 0)
            .unwrap_or_else(|| panic!("no count of {counted}: {said}"))
    })
}

/// Holds the first and a later drawing of each slow frame chosen to the
/// README's limits, however its text was built.
fn assert_drawn_within_the_stated_limits(chosen: impl Fn(SlowFrames) -> bool) {
    for (frames, slow) in SlowFrames::ALL.into_iter().enumerate() {
        if !chosen(slow) {
            continue;
        }
        for (text, (name, built)) in adversarial_texts().iter().enumerate() {
            if !stated_limits_hold_here() {
                let costs = slow.draw(built, 2);
                assert!(
                    costs.iter().copied().all(drawn_in_bounded_time),
                    "{name}, {slow:?}, took {costs:?}"
                );
                continue;
            }
            let [none, one, two] = [0, 1, 2].map(|times| work_to_draw(frames, text, times));
            for (drawing, before, after, limit) in [
                ("first", none, one, slow.limits()[0]),
                ("later", one, two, slow.limits()[1]),
            ] {
                let instructions = after[0].saturating_sub(before[0]);
                let cycles = after[1].saturating_sub(before[1]);
                let limit = u64::try_from(limit.as_millis()).expect("a small limit");
                assert!(
                    instructions > INSTRUCTIONS_A_MILLISECOND,
                    "{name}, {slow:?}, {drawing}: nothing was drawn"
                );
                assert!(
                    instructions < limit * INSTRUCTIONS_A_MILLISECOND
                        && cycles < limit * CYCLES_ALLOWED,
                    "{name}, {slow:?}, {drawing} took {instructions} instructions and \
                     {cycles} cycles, past what the Mac does in {limit} ms"
                );
            }
        }
    }
}

#[test]
fn adversarial_text_draws_within_the_stated_limit_for_a_built_in_theme() {
    assert_drawn_within_the_stated_limits(|slow| matches!(slow, SlowFrames::BuiltInTheme { .. }));
}

#[test]
fn adversarial_text_draws_within_the_stated_limit_for_the_largest_theme() {
    assert_drawn_within_the_stated_limits(|slow| matches!(slow, SlowFrames::LargestTheme));
}

#[test]
fn the_theme_that_shows_the_most_rows_draws_within_the_stated_limit() {
    assert_drawn_within_the_stated_limits(|slow| matches!(slow, SlowFrames::MostRows));
}
