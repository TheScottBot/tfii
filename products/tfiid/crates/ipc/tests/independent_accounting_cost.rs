//! Measures what settling a session's Things after every report costs the
//! daemon (test-T5): one Thing change batches against a full registry of
//! 7,500 Things across three sessions, with the proposed bounds. Ignored by
//! default; run with `--release --ignored --nocapture` and read the lines
//! it prints, since timings are not assertions a shared machine can keep.
#![cfg(unix)]

mod common;

use std::time::{Duration, Instant};

use common::{BROWSER_LIKE, OWNED_MULTIPLE, start_daemon_with};
use tfii_client::ConsumerClient;
use tfii_protocol::generated::{ProviderChange, Query, SearchLimit};
use tfii_provider_contract::fixtures::provided_thing;
use tfii_provider_contract::provider_double::ProviderDouble;
use tfiid_ipc::configuration::DaemonBounds;

const BATCHES: usize = 1_000;
const SEARCHES: usize = 200;

async fn search_once(consumer: &mut ConsumerClient, text: &str) -> usize {
    consumer
        .search(
            Query::try_from(text).expect("short"),
            SearchLimit::new_const(20),
        )
        .await
        .expect("searched")
        .len()
}

/// Sends one Thing change batches back to back and gives the mean time per
/// batch until the last is applied.
async fn mean_batch_time(
    changing: &ProviderDouble,
    consumer: &mut ConsumerClient,
    round: usize,
) -> Duration {
    let started = Instant::now();
    for index in 0..BATCHES {
        changing
            .send_changes(vec![ProviderChange::Changed {
                thing: provided_thing("pulse", &format!("Pulse {round} {index}")),
            }])
            .await
            .expect("sent");
    }
    let marker = format!("Marker{round}");
    changing
        .send_changes(vec![ProviderChange::Changed {
            thing: provided_thing("pulse", &marker),
        }])
        .await
        .expect("sent");
    while search_once(consumer, &marker).await == 0 {
        tokio::task::yield_now().await;
    }
    started.elapsed() / u32::try_from(BATCHES).expect("small")
}

fn percentile(sorted: &[Duration], share: f64) -> Duration {
    let last = sorted.len() - 1;
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss
    )]
    let position = ((last as f64) * share).round() as usize;
    sorted[position]
}

async fn search_latencies(consumer: &mut ConsumerClient) -> (Duration, Duration) {
    let mut latencies = Vec::with_capacity(SEARCHES);
    for _ in 0..SEARCHES {
        let started = Instant::now();
        search_once(consumer, "tab").await;
        latencies.push(started.elapsed());
        tokio::time::sleep(Duration::from_millis(3)).await;
    }
    latencies.sort();
    (percentile(&latencies, 0.5), percentile(&latencies, 0.99))
}

async fn full_sessions(test: &common::TestDaemon) -> Vec<ProviderDouble> {
    let mut sessions = Vec::new();
    for label in ["One", "Two", "Three"] {
        let titles: Vec<(String, String)> = (0..2_500)
            .map(|index| {
                (
                    format!("t{index}"),
                    format!("Tab {index} of window {label}"),
                )
            })
            .collect();
        let borrowed: Vec<(&str, &str)> = titles
            .iter()
            .map(|(local, title)| (local.as_str(), title.as_str()))
            .collect();
        sessions.push(
            test.provider(BROWSER_LIKE, label, &borrowed)
                .await
                .expect("session"),
        );
    }
    sessions
}

#[tokio::test]
#[ignore = "a measurement; run with --release --ignored --nocapture"]
async fn settling_after_every_batch_against_a_full_registry() {
    for full in [false, true] {
        let test = start_daemon_with(
            DaemonBounds {
                maximum_things_total: 7_501,
                ..DaemonBounds::PROPOSED
            },
            None,
        );
        let _sessions = if full {
            full_sessions(&test).await
        } else {
            Vec::new()
        };
        let expected = if full { 7_500 } else { 0 };
        test.wait_for_thing_count(expected).await;
        let changing = test
            .provider(OWNED_MULTIPLE, "Pulse", &[("pulse", "Pulse")])
            .await
            .expect("session");
        test.wait_for_thing_count(expected + 1).await;
        let mut consumer = test.consumer().await;
        let per_batch = mean_batch_time(&changing, &mut consumer, 0).await;
        let (idle_median, idle_tail) = search_latencies(&mut consumer).await;
        // A steady 100 batches a second while the consumer searches.
        let streaming = tokio::spawn(async move {
            let mut ticks = tokio::time::interval(Duration::from_millis(10));
            for index in 0..u32::MAX {
                ticks.tick().await;
                if changing
                    .send_changes(vec![ProviderChange::Changed {
                        thing: provided_thing("pulse", &format!("Stream {index}")),
                    }])
                    .await
                    .is_err()
                {
                    break;
                }
            }
        });
        let (busy_median, busy_tail) = search_latencies(&mut consumer).await;
        streaming.abort();
        println!(
            "MEASURE things={} per_batch={per_batch:?} cpu_at_100_per_second={:.1}% \
             search_idle_p50={idle_median:?} p99={idle_tail:?} \
             search_during_stream_p50={busy_median:?} p99={busy_tail:?}",
            expected + 1,
            per_batch.as_secs_f64() * 100.0 * 100.0
        );
    }
}
