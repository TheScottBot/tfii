//! WE4 tests first: the latency benchmark against Appendix A's target, the
//! 95th percentile under 20 milliseconds at 5,000 Things. Ignored by default
//! because only a release build measures anything meaningful. Run it with
//! `cargo test -p tfiid-search --release --test search_latency`, passing the
//! test binary `--ignored` and `--nocapture` after the end of options marker.

mod common;

use std::time::{Duration, Instant};

use common::{search_params, synthetic_registry};
use tfiid_search::{RecencyMode, SearchIndex};

const THING_COUNT: usize = 5_000;
const SEED: u64 = 6;
const REPETITIONS: usize = 20;
const TARGET_95TH_PERCENTILE: Duration = Duration::from_millis(20);
const RESULT_LIMIT: i64 = 50;

/// Twenty queries of one to sixteen characters, as experiment 6 used, plus
/// filters and the longest shapes the grammar allows.
const QUERIES: &[&str] = &[
    "s",
    "re",
    "sto",
    "path",
    "stopb",
    "review",
    "stopbath",
    "garden re",
    "kernel log",
    "invoice dra",
    "release note",
    "journal metric",
    "summary report q",
    "harbour vector o",
    "spec stopbath",
    "github stopbath",
    "kind:browser.tab review",
    "app:firefox update",
    "provider:terminal",
    "a b c d e f g h i j k l m n o p",
];

fn percentile(sorted_durations: &[Duration], fraction_numerator: usize) -> Duration {
    let position = (sorted_durations.len() * fraction_numerator).div_ceil(100);
    sorted_durations[position.saturating_sub(1)]
}

#[test]
#[ignore = "a benchmark: run in a release build with --ignored --nocapture"]
fn search_latency_at_five_thousand_things_is_within_the_appendix_a_target() {
    let input = synthetic_registry(THING_COUNT, SEED);
    let build_started = Instant::now();
    let index = SearchIndex::build(input).expect("the synthetic registry is well formed");
    let build_duration = build_started.elapsed();
    assert_eq!(index.len(), THING_COUNT);

    let mut durations = Vec::with_capacity(QUERIES.len() * REPETITIONS * 2);
    for recency in [RecencyMode::Off, RecencyMode::On] {
        for _ in 0..REPETITIONS {
            for query in QUERIES {
                let params = search_params(query, RESULT_LIMIT);
                let started = Instant::now();
                let results = index.search(&params, recency).expect("accepted");
                durations.push(started.elapsed());
                assert!(results.len() <= usize::try_from(RESULT_LIMIT).expect("small"));
            }
        }
    }
    durations.sort();
    let p50 = percentile(&durations, 50);
    let p95 = percentile(&durations, 95);
    let maximum = durations.last().copied().unwrap_or_default();
    println!(
        "search latency at {THING_COUNT} Things over {} searches: p50 {p50:?}, p95 {p95:?}, max {maximum:?}; index build {build_duration:?}",
        durations.len()
    );
    assert!(p95 < TARGET_95TH_PERCENTILE, "p95 {p95:?}");
}
