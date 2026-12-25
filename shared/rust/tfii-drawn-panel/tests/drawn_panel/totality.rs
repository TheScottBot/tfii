//! The renderer is total (WE14): any panel state within the bounds and any
//! valid theme draws, at any scale drawn, in bounded time and memory.

use std::time::{Duration, Instant};

use proptest::prelude::*;
use tfii_drawn_panel::{
    MAXIMUM_CACHED_GLYPH_BYTES, MAXIMUM_DETAIL_BYTES, MAXIMUM_FALLBACK_FONTS,
    MAXIMUM_MARKED_TEXT_BYTES, MAXIMUM_NOTICE_BYTES, MAXIMUM_NOTICES, MAXIMUM_QUERY_BYTES,
    MAXIMUM_ROWS, MAXIMUM_SCALE, MAXIMUM_TITLE_BYTES, MINIMUM_SCALE, NUMERIC_TOKEN_BOUNDS,
    PanelColour, PanelFonts, PanelRenderer, PanelTheme,
};

use crate::support::{FrameFixture, RowFixture, thyme_theme, vendored_fonts};

/// No frame may take longer than this to draw. Real frames take
/// milliseconds; this bound only says the work always ends, measured on the
/// largest frame any valid theme draws.
const FRAME_TIME_BOUND: Duration = Duration::from_secs(10);

/// The limits the README states, on an Apple silicon Mac with the
/// renderer built optimised, as the workspace builds it in development:
/// any frame of a built in theme at 100% or 200%, and the first and later
/// frames of any valid theme at the largest scale. The first frame draws
/// the background, whose glow is blurred over the whole frame; later frames
/// copy it.
const BUILT_IN_THEME_FRAME_LIMIT: Duration = Duration::from_millis(100);
const ANY_THEME_FIRST_FRAME_LIMIT: Duration = Duration::from_secs(2);
const ANY_THEME_LATER_FRAME_LIMIT: Duration = Duration::from_millis(250);

/// The limit a timed test holds on the machine running it. The README's
/// limits are stated for an Apple silicon Mac and are asserted there by the
/// pre-push checks, which run on the author's Mac before every push. CI's
/// runners are shared virtual machines: its Windows runner drew piled
/// combining marks in 103 ms and its macOS runner in 122 ms at the fastest,
/// where the Mac takes about 30 ms. So under CI (the `CI` variable set),
/// and on any host that is not an Apple silicon Mac, a frame is held to
/// `FRAME_TIME_BOUND`, which still shows the renderer finishes in bounded
/// time without measuring another machine against the Mac's numbers.
fn limit_on_this_host(stated_limit: Duration) -> Duration {
    let reference_machine = cfg!(all(target_os = "macos", target_arch = "aarch64"));
    let running_under_continuous_integration = std::env::var_os("CI").is_some();
    if reference_machine && !running_under_continuous_integration {
        stated_limit
    } else {
        FRAME_TIME_BOUND
    }
}

/// How many times a timed draw is measured at most before its fastest run
/// is compared with its limit.
const TIMED_RUNS: usize = 5;

/// The pause before a timed draw is measured again. A thread that has
/// just slept is favoured by the scheduler over threads that keep running,
/// so a run after a pause is less likely to wait behind other work.
const PAUSE_BEFORE_TIMING_AGAIN: Duration = Duration::from_millis(50);

/// The fastest of a run already measured and up to `TIMED_RUNS` more,
/// measured only while none is within `limit`. The fastest run is what the
/// renderer costs; slower runs are the machine's noise, as on a loaded or
/// shared CI runner, where a single run once measured 109 ms against a
/// 100 ms limit at a load average of 22 on 12 cores. Stopping at the first
/// run within the limit gives the verdict measuring them all would, since
/// the fastest is then within it too, and keeps a usual run to one
/// measurement. The limits themselves are not loosened.
fn fastest_run_after(
    first_run: Duration,
    limit: Duration,
    mut measure: impl FnMut() -> Duration,
) -> Duration {
    let mut fastest = first_run;
    for _ in 0..TIMED_RUNS {
        if fastest < limit {
            break;
        }
        std::thread::sleep(PAUSE_BEFORE_TIMING_AGAIN);
        fastest = fastest.min(measure());
    }
    fastest
}

/// How long the frame takes to draw with a fresh renderer, holding
/// nothing, whether or not it draws: whether it does is asserted apart.
fn timed_draw_with_nothing_held(
    fixture: &FrameFixture,
    theme: &PanelTheme,
    fonts: &PanelFonts,
    scale: f64,
) -> Duration {
    let mut fresh_renderer = PanelRenderer::new();
    let started = Instant::now();
    let drawn = fixture.draw(&mut fresh_renderer, theme, fonts, scale);
    let elapsed = started.elapsed();
    drop(drawn);
    elapsed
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
        let started = Instant::now();
        let drawn_frame = fixture.draw(&mut renderer, &theme, &vendored_fonts(), scale);
        let elapsed = started.elapsed();
        let drawn_frame = drawn_frame.map_err(|refusal| {
            TestCaseError::fail(format!("a valid state was refused: {refusal}"))
        })?;
        // Past the bound, timed again with nothing held, as the first was.
        let fastest = fastest_run_after(elapsed, FRAME_TIME_BOUND, || {
            timed_draw_with_nothing_held(&fixture, &theme, &vendored_fonts(), scale)
        });
        prop_assert!(fastest < FRAME_TIME_BOUND, "took {fastest:?} at the fastest");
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
    let started = Instant::now();
    let drawn_frame = fixture
        .draw(&mut renderer, &theme, &fonts, MAXIMUM_SCALE)
        .expect("the largest valid frame draws");
    let elapsed = started.elapsed();
    // Past the bound, timed again with nothing held, as the first was.
    let fastest = fastest_run_after(elapsed, FRAME_TIME_BOUND, || {
        timed_draw_with_nothing_held(&fixture, &theme, &fonts, MAXIMUM_SCALE)
    });
    assert!(
        fastest < FRAME_TIME_BOUND,
        "took {fastest:?} at the fastest"
    );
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

/// How long the first draw of the frame took, with nothing held, and the
/// next.
fn first_and_later_draw(theme: &PanelTheme, fixture: &FrameFixture, scale: f64) -> [Duration; 2] {
    let mut renderer = PanelRenderer::new();
    [0, 1].map(|_| {
        let started = Instant::now();
        fixture
            .draw(&mut renderer, theme, &vendored_fonts(), scale)
            .expect("an adversarial frame within the bounds draws");
        started.elapsed()
    })
}

/// The fastest first and later draws of the frame, each pair measured with
/// a fresh renderer, up to `TIMED_RUNS` pairs until both are within their
/// limits (`fastest_run_after` says why the fastest run is compared).
fn fastest_first_and_later_draw(
    theme: &PanelTheme,
    fixture: &FrameFixture,
    scale: f64,
    [first_limit, later_limit]: [Duration; 2],
) -> [Duration; 2] {
    let mut fastest = [Duration::MAX; 2];
    for timed_run in 0..TIMED_RUNS {
        if timed_run > 0 {
            std::thread::sleep(PAUSE_BEFORE_TIMING_AGAIN);
        }
        let [first, later] = first_and_later_draw(theme, fixture, scale);
        fastest = [fastest[0].min(first), fastest[1].min(later)];
        if fastest[0] < first_limit && fastest[1] < later_limit {
            break;
        }
    }
    fastest
}

/// The stated limit for the built in themes (README): any frame of Thyme,
/// at 100% and 200%, is drawn in under this, however its text was built,
/// on an Apple silicon Mac outside CI (`limit_on_this_host`).
#[test]
fn adversarial_text_draws_within_the_stated_limit_for_a_built_in_theme() {
    for (name, text) in adversarial_texts() {
        let fixture = adversarial_frame(&text);
        for scale in [1.0, 2.0] {
            let [first, later] = fastest_first_and_later_draw(
                &thyme_theme(),
                &fixture,
                scale,
                [limit_on_this_host(BUILT_IN_THEME_FRAME_LIMIT); 2],
            );
            let slowest = first.max(later);
            assert!(
                slowest < limit_on_this_host(BUILT_IN_THEME_FRAME_LIMIT),
                "{name} at {scale}x took {slowest:?} at the fastest"
            );
        }
    }
}

/// The stated limits for any valid theme (README): the largest theme at the
/// largest scale, with the most notices, is drawn in under these.
#[test]
fn adversarial_text_draws_within_the_stated_limit_for_the_largest_theme() {
    let mut theme = thyme_theme();
    for token_bound in NUMERIC_TOKEN_BOUNDS {
        set_numeric_token(&mut theme, token_bound.token, token_bound.maximum);
    }
    for (name, text) in adversarial_texts() {
        let [first, later] = fastest_first_and_later_draw(
            &theme,
            &adversarial_frame(&text),
            MAXIMUM_SCALE,
            [
                limit_on_this_host(ANY_THEME_FIRST_FRAME_LIMIT),
                limit_on_this_host(ANY_THEME_LATER_FRAME_LIMIT),
            ],
        );
        assert!(
            first < limit_on_this_host(ANY_THEME_FIRST_FRAME_LIMIT),
            "{name} first took {first:?} at the fastest"
        );
        assert!(
            later < limit_on_this_host(ANY_THEME_LATER_FRAME_LIMIT),
            "{name} later took {later:?} at the fastest"
        );
    }
}

/// The list has room for `visible_rows` rows of three lines, so a theme with
/// the lowest `row_pitch` and the tallest detail line, whose lines overlap,
/// shows 180 rows of two (T37). Each of its frames has the limit of a first
/// frame, which the README states apart.
#[test]
fn the_theme_that_shows_the_most_rows_draws_within_the_stated_limit() {
    let mut theme = thyme_theme();
    for token_bound in NUMERIC_TOKEN_BOUNDS {
        let value = if token_bound.token == "row_pitch" {
            token_bound.minimum
        } else {
            token_bound.maximum
        };
        set_numeric_token(&mut theme, token_bound.token, value);
    }
    let limit = limit_on_this_host(ANY_THEME_FIRST_FRAME_LIMIT);
    for (name, text) in adversarial_texts() {
        let mut fixture = adversarial_frame(&text);
        fixture.notices.clear();
        for row in &mut fixture.rows {
            row.neighbours.clear();
        }
        let [first, later] =
            fastest_first_and_later_draw(&theme, &fixture, MAXIMUM_SCALE, [limit; 2]);
        assert!(first < limit, "{name} first took {first:?} at the fastest");
        assert!(later < limit, "{name} later took {later:?} at the fastest");
    }
}
