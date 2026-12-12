//! Latency under adversarial queries at Appendix A's 5,000 Things, against
//! the 95th percentile target of 20 milliseconds. Ignored by default because
//! only a release build measures anything meaningful; run with
//! `cargo test -p tfiid-search --release --test independent`, passing the test
//! binary `--ignored` and `--nocapture` after the end of options marker.

use std::time::{Duration, Instant};

use crate::common::{search_params, synthetic_registry};
use tfiid_search::{RecencyMode, SearchIndex};

const THING_COUNT: usize = 5_000;
const REPETITIONS: usize = 10;
const TARGET_95TH_PERCENTILE: Duration = Duration::from_millis(20);

fn adversarial_queries() -> Vec<String> {
    let every_letter_term = "etaoinshrdlucmfwypvbgkqjxz";
    vec![
        "a b c d e f g h i j k l m n o p".to_owned(),
        "e e e e e e e e e e e e e e e e".to_owned(),
        "e".repeat(512),
        "ea".repeat(256),
        std::iter::repeat_n("eeeeeeeeeeeeeeeeeeeeeeeeeeeeeee", 16)
            .collect::<Vec<_>>()
            .join(" "),
        std::iter::repeat_n(every_letter_term, 16)
            .collect::<Vec<_>>()
            .join(" "),
        std::iter::repeat_n("reviewrelease", 16)
            .collect::<Vec<_>>()
            .join(" "),
        "é".repeat(512),
        std::iter::repeat_n("\"e e e e e e e e e e e e e e e\"", 16)
            .collect::<Vec<_>>()
            .join(" "),
        format!(
            "{} {}",
            (0..16)
                .map(|index| format!("kind:k{index}"))
                .collect::<Vec<_>>()
                .join(" "),
            "a b c d e f g h i j k l m n o p"
        ),
    ]
}

#[test]
#[ignore = "a benchmark: run in a release build with --ignored --nocapture"]
fn adversarial_queries_at_five_thousand_things_stay_within_the_appendix_a_target() {
    let index = SearchIndex::build(synthetic_registry(THING_COUNT, 6)).expect("well formed");
    let mut durations = Vec::new();
    for query in adversarial_queries() {
        let params = search_params(&query, 200);
        let mut per_query = Vec::new();
        for recency in [RecencyMode::Off, RecencyMode::On] {
            for _ in 0..REPETITIONS {
                let started = Instant::now();
                let results = index.search(&params, recency).expect("accepted");
                per_query.push(started.elapsed());
                assert!(results.len() <= 200);
            }
        }
        per_query.sort();
        let label: String = query.chars().take(40).collect();
        println!(
            "{label:?} ({} characters): median {:?}, max {:?}",
            query.chars().count(),
            per_query[per_query.len() / 2],
            per_query.last().copied().unwrap_or_default()
        );
        durations.extend(per_query);
    }
    durations.sort();
    let position = (durations.len() * 95).div_ceil(100);
    let p95 = durations[position.saturating_sub(1)];
    println!(
        "adversarial p95 {p95:?}, max {:?}",
        durations.last().copied().unwrap_or_default()
    );
    assert!(p95 < TARGET_95TH_PERCENTILE, "p95 {p95:?}");
}
