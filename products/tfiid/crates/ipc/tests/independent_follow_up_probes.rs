//! Independent probes of the follow up to C4's findings (test-T5): a new
//! connection taking the place of the one longest waiting for its hello,
//! each run's random epoch base, and cursor parts of ASCII digits only.
#![cfg(unix)]

mod common;

use std::io::{BufRead, BufReader};
use std::process::{Command, Stdio};
use std::time::Duration;

use common::{BROWSER_LIKE, OWNED_MULTIPLE, OWNED_SINGLE, start_daemon, start_daemon_with};
use tfii_client::CallError;
use tfii_protocol::generated::{Cursor, HelloParams, ListLimit};
use tfii_provider_contract::raw_peer::{RawPeer, RawRead};
use tfii_provider_contract::spawned_child::SpawnedChild;
use tfiid_ipc::configuration::DaemonBounds;
use tfiid_ipc::events::RefusalCategory;
use tfiid_registry::{
    AliasRuleSet, ProviderSessionHello, Registry, RegistryLimits, SessionEpoch, SessionRefusal,
};

/// Eight places, two held back from consumers.
fn eight_places() -> DaemonBounds {
    DaemonBounds {
        maximum_connections: 8,
        reserved_provider_connections: 2,
        ..common::test_bounds()
    }
}

fn displaced(test: &common::TestDaemon) -> u64 {
    test.daemon
        .counters()
        .refusals(RefusalCategory::PlaceTakenBeforeHello)
}

async fn wait_for_displaced(test: &common::TestDaemon, count: u64) {
    test.wait_for(|daemon| {
        daemon
            .counters()
            .refusals(RefusalCategory::PlaceTakenBeforeHello)
            == count
    })
    .await;
}

/// Opens `count` connections, each sending `opening` and then nothing more.
async fn waiting_peers(test: &common::TestDaemon, count: usize, opening: &[u8]) -> Vec<RawPeer> {
    let mut peers = Vec::new();
    for _ in 0..count {
        let mut peer = test.raw_peer().await;
        if !opening.is_empty() {
            peer.send_bytes(opening).await.expect("sent");
        }
        peers.push(peer);
    }
    peers
}

/// The first half of a provider's hello, a line never finished.
const HALF_A_HELLO: &[u8] = br#"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"prov"#;

#[tokio::test]
async fn displacement_is_oldest_first_and_the_newest_waiting_connection_may_still_say_hello() {
    for opening in [&b""[..], HALF_A_HELLO] {
        let test = start_daemon_with(eight_places(), None);
        let mut consumers = Vec::new();
        for _ in 0..6 {
            consumers.push(test.consumer().await);
        }
        // Two places are free: the first two take them, and each of the
        // next eighteen takes the place of the longest waiting.
        let mut waiting = waiting_peers(&test, 20, opening).await;
        wait_for_displaced(&test, 18).await;
        for (index, peer) in waiting.iter_mut().enumerate().take(18) {
            assert_eq!(peer.read().await, RawRead::Closed, "connection {index}");
        }
        // The newest is still waiting: a silent one may still say hello as
        // a provider (one that sent half a line cannot finish it as one).
        let mut newest = waiting.pop().expect("twenty");
        if opening.is_empty() {
            newest
                .send_json(&common::raw_provider_hello(BROWSER_LIKE, "Newest"))
                .await
                .expect("sent");
            assert_eq!(newest.expect_message().await["result"]["method"], "hello");
        }
        // A provider takes the place of the one left waiting.
        let _window = test
            .provider(OWNED_SINGLE, "Windows", &[])
            .await
            .expect("a provider gets in");
        assert_eq!(displaced(&test), 19);
        assert_eq!(
            test.daemon
                .counters()
                .refusals(RefusalCategory::TooManyConnections),
            0
        );
    }
}

#[tokio::test]
async fn with_every_place_held_after_hello_a_new_connection_is_refused_and_no_place_leaks() {
    let test = start_daemon_with(eight_places(), None);
    // A flood that comes and goes first, so a leaked or doubly returned
    // place would show below.
    for _ in 0..3 {
        let flood = waiting_peers(&test, 30, HALF_A_HELLO).await;
        drop(flood);
    }
    test.wait_for(|daemon| {
        daemon
            .counters()
            .refusals(RefusalCategory::PlaceTakenBeforeHello)
            >= 66
    })
    .await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    let mut consumers = Vec::new();
    for _ in 0..6 {
        consumers.push(test.consumer().await);
    }
    let _first = test
        .provider(OWNED_SINGLE, "Windows", &[])
        .await
        .expect("the seventh place");
    let _second = test
        .provider(OWNED_MULTIPLE, "Second", &[])
        .await
        .expect("the eighth place");
    test.wait_for_session_count(2).await;
    let before = displaced(&test);
    let mut ninth = test.raw_peer().await;
    assert_eq!(ninth.read().await, RawRead::Closed);
    assert_eq!(
        test.daemon
            .counters()
            .refusals(RefusalCategory::TooManyConnections),
        1
    );
    assert_eq!(
        displaced(&test),
        before,
        "a connection after hello was displaced"
    );
}

#[tokio::test]
async fn the_hello_timeout_still_ends_connections_that_kept_their_place() {
    let test = start_daemon_with(eight_places(), None);
    let mut waiting = waiting_peers(&test, 10, HALF_A_HELLO).await;
    wait_for_displaced(&test, 2).await;
    assert!(test.clock.wait_for_sleeper(test.bounds.hello_timeout).await);
    test.clock.advance(test.bounds.hello_timeout);
    for peer in &mut waiting {
        assert_eq!(peer.read().await, RawRead::Closed);
    }
    test.wait_for(|daemon| daemon.counters().refusals(RefusalCategory::HelloTimedOut) == 8)
        .await;
    // Every place is free again.
    let mut consumers = Vec::new();
    for _ in 0..6 {
        consumers.push(test.consumer().await);
    }
}

/// How many of `attempts` providers, each starting while a thread floods
/// the daemon with connections that never say hello, were displaced
/// before their hello was read.
async fn providers_displaced_under_a_flood(bounds: DaemonBounds, attempts: usize) -> usize {
    let test = start_daemon_with(bounds, None);
    let socket_path = test.endpoint.socket_path().to_path_buf();
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let flood_stop = std::sync::Arc::clone(&stop);
    let flooder = std::thread::spawn(move || {
        let mut held = std::collections::VecDeque::new();
        while !flood_stop.load(std::sync::atomic::Ordering::Relaxed) {
            if let Ok(stream) = std::os::unix::net::UnixStream::connect(&socket_path) {
                held.push_back(stream);
                if held.len() > 200 {
                    held.pop_front();
                }
            }
        }
    });
    // As a real provider would, a refused connect is tried again after a
    // millisecond, for at most a second; what is counted is a provider
    // whose connection was taken in but closed before its welcome.
    let mut failed = 0;
    let mut connect_retries = 0;
    for index in 0..attempts {
        let mut outcome = None;
        for _ in 0..1_000 {
            match test
                .provider(BROWSER_LIKE, &format!("Flooded {index}"), &[])
                .await
            {
                Err(tfii_client::ClientError::Connect(_)) => {
                    connect_retries += 1;
                    tokio::time::sleep(Duration::from_millis(1)).await;
                }
                other => {
                    outcome = Some(other);
                    break;
                }
            }
        }
        match outcome {
            Some(Ok(provider)) => provider.goodbye().await,
            Some(Err(error)) => {
                if failed < 2 {
                    println!("MEASURE error {error:?}");
                }
                failed += 1;
            }
            None => println!("MEASURE never connected in a second"),
        }
    }
    println!("MEASURE connect retries {connect_retries}");
    stop.store(true, std::sync::atomic::Ordering::Relaxed);
    flooder.join().expect("the flood ends");
    let counters = test.daemon.counters();
    println!(
        "MEASURE displaced {} too many {} timed out {} sessions started {}",
        counters.refusals(RefusalCategory::PlaceTakenBeforeHello),
        counters.refusals(RefusalCategory::TooManyConnections),
        counters.refusals(RefusalCategory::HelloTimedOut),
        counters.sessions_started()
    );
    failed
}

#[tokio::test]
#[ignore = "a measurement under a real flood; run with --ignored --nocapture"]
async fn how_often_a_flood_displaces_a_provider_mid_hello() {
    for places in [8, 64] {
        let bounds = DaemonBounds {
            maximum_connections: places,
            reserved_provider_connections: 2,
            ..common::test_bounds()
        };
        let failed = providers_displaced_under_a_flood(bounds, 200).await;
        println!("MEASURE places={places} providers displaced {failed} of 200");
    }
}

fn limits() -> RegistryLimits {
    RegistryLimits {
        maximum_sessions_per_provider: 8,
        maximum_things_per_session: 10,
    }
}

fn provider_hello(label: &str) -> ProviderSessionHello {
    let params: HelloParams =
        serde_json::from_value(common::raw_provider_hello(BROWSER_LIKE, label)["params"].clone())
            .expect("a hello");
    ProviderSessionHello::try_from(params).expect("a provider hello")
}

/// The epochs a registry with `base` issues to its first two sessions.
fn first_two_epochs(base: i64) -> [Result<i64, SessionRefusal>; 2] {
    let mut registry = Registry::issuing_epochs_after(limits(), AliasRuleSet::default(), base);
    ["One", "Two"].map(|label| {
        registry
            .open_session(provider_hello(label))
            .map(SessionEpoch::get)
    })
}

#[test]
fn epochs_never_pass_the_bound_whatever_the_base() {
    const EPOCH_MAXIMUM: i64 = 9_007_199_254_740_991;
    assert!(SessionEpoch::new(EPOCH_MAXIMUM).is_some());
    assert!(SessionEpoch::new(EPOCH_MAXIMUM + 1).is_none());
    assert_eq!(
        first_two_epochs(EPOCH_MAXIMUM - 1),
        [Ok(EPOCH_MAXIMUM), Err(SessionRefusal::EpochsExhausted)]
    );
    assert_eq!(
        first_two_epochs(EPOCH_MAXIMUM),
        [
            Err(SessionRefusal::EpochsExhausted),
            Err(SessionRefusal::EpochsExhausted)
        ]
    );
    // Outside the bound, or not an epoch at all: as if no base.
    for base in [EPOCH_MAXIMUM + 1, i64::MAX, 0, -1, i64::MIN] {
        assert_eq!(first_two_epochs(base), [Ok(1), Ok(2)], "base {base}");
    }
    assert_eq!(first_two_epochs(1), [Ok(2), Ok(3)]);
    // The largest base a run draws leaves 2 to the 52 epochs above it.
    let largest_drawn = (1_i64 << 52) - 1;
    assert_eq!(
        first_two_epochs(largest_drawn),
        [Ok(largest_drawn + 1), Ok(largest_drawn + 2)]
    );
    assert!(EPOCH_MAXIMUM - largest_drawn >= 1 << 52);
    // `Registry::new` still begins at 1.
    let mut fresh = Registry::new(limits(), AliasRuleSet::default());
    assert_eq!(
        fresh
            .open_session(provider_hello("One"))
            .map(SessionEpoch::get),
        Ok(1)
    );
}

/// Set in a child process to make it report its daemon's first epoch.
const REPORT_FIRST_EPOCH: &str = "TFII_INDEPENDENT_REPORT_FIRST_EPOCH";

/// Not a probe on its own: run as a child process, it prints the first
/// epoch its daemon issues.
#[tokio::test]
async fn first_epoch_reporting_child_for_the_randomness_probe() {
    if std::env::var_os(REPORT_FIRST_EPOCH).is_none() {
        return;
    }
    let test = start_daemon();
    let _provider = test
        .provider(BROWSER_LIKE, "Child", &[])
        .await
        .expect("session");
    test.wait_for_session_count(1).await;
    println!("first epoch {}", test.daemon.live_sessions()[0].epoch.get());
}

fn first_epoch_of_a_new_process() -> i64 {
    // Held until its epoch is read, then stopped and reaped, also when no
    // epoch arrives.
    let mut child = SpawnedChild::spawn(
        Command::new(std::env::current_exe().expect("the test binary"))
            .args([
                "--exact",
                "first_epoch_reporting_child_for_the_randomness_probe",
                "--nocapture",
            ])
            .env(REPORT_FIRST_EPOCH, "1")
            .stdout(Stdio::piped())
            .stderr(Stdio::null()),
    );
    let output = child.stdout.take().expect("piped");
    BufReader::new(output)
        .lines()
        .map_while(Result::ok)
        .find_map(|line| {
            line.strip_prefix("first epoch ")
                .and_then(|epoch| epoch.parse().ok())
        })
        .expect("the child reports an epoch")
}

#[test]
fn each_run_draws_its_own_epoch_base() {
    let firsts: Vec<i64> = (0..12).map(|_| first_epoch_of_a_new_process()).collect();
    let distinct: std::collections::BTreeSet<i64> = firsts.iter().copied().collect();
    assert_eq!(distinct.len(), firsts.len(), "{firsts:?}");
    assert!(
        firsts.iter().all(|first| (1..=1 << 52).contains(first)),
        "{firsts:?}"
    );
    // Spread over the range, not clustered at its foot: with twelve uniform
    // draws, at least one lies in the upper half nearly always (one chance
    // in 4,096 of failing by luck), and none below 2 to the 32 nearly always.
    assert!(firsts.iter().any(|first| *first > 1 << 51), "{firsts:?}");
    assert!(firsts.iter().all(|first| *first > 1 << 32), "{firsts:?}");
}

#[tokio::test]
async fn two_daemons_in_one_process_draw_different_bases() {
    let mut firsts = Vec::new();
    for label in ["First", "Second"] {
        let test = start_daemon();
        let _provider = test
            .provider(BROWSER_LIKE, label, &[])
            .await
            .expect("session");
        test.wait_for_session_count(1).await;
        firsts.push(test.daemon.live_sessions()[0].epoch.get());
    }
    assert_ne!(firsts[0], firsts[1]);
}

#[tokio::test]
async fn cursor_parts_of_anything_but_plain_ascii_digits_are_refused() {
    // Two Things, the provider's local ids out of order, so the listing
    // has a second page.
    let test = start_daemon();
    let one = ListLimit::new_const(1);
    let _chromium = test
        .provider(
            BROWSER_LIKE,
            "Chromium",
            &[("tab-2", "Second"), ("tab-1", "First")],
        )
        .await
        .expect("session");
    test.wait_for_thing_count(2).await;
    let mut consumer = test.consumer().await;
    let (_, given) = consumer.list(one, None).await.expect("listed");
    let given = given.expect("a cursor");
    let (generation, offset) = given.split_once('.').expect("the documented form");
    let refused_forms = [
        format!("+{generation}.{offset}"),
        format!("{generation}.+{offset}"),
        format!("{generation}.\u{0661}"),
        format!("{generation}.\u{FF11}"),
        format!("{generation}.\u{B9}"),
        format!("{generation}\u{0660}.{offset}"),
        format!("{generation}."),
        format!(".{offset}"),
        ".".to_owned(),
        format!("{generation}.{offset}\t"),
        format!("{generation}.{offset}\n"),
        format!("{generation} .{offset}"),
        format!("{generation}.\u{A0}{offset}"),
        format!("{generation}.{}", "9".repeat(100)),
        format!("{generation}.18446744073709551616"),
        format!("{generation}.2"),
        format!("{generation}.{offset}.{offset}"),
        format!("{generation}_{offset}"),
    ];
    for form in &refused_forms {
        let outcome = consumer
            .list(
                one,
                Some(Cursor::try_from(form.clone()).expect("within the schema")),
            )
            .await;
        assert!(
            matches!(outcome, Err(CallError::Refused { code: -32602, .. })),
            "the cursor {form:?} was not refused"
        );
    }
    assert_eq!(
        test.daemon
            .counters()
            .refusals(RefusalCategory::InvalidCursor),
        u64::try_from(refused_forms.len()).expect("small")
    );
    // Leading zeros are plain digits naming the same place: accepted, and
    // they give the same page as the cursor given.
    let (given_page, _) = consumer
        .list(one, Some(given.clone()))
        .await
        .expect("the given cursor");
    let padded = Cursor::try_from(format!("000{generation}.00{offset}")).expect("short");
    let (padded_page, _) = consumer
        .list(one, Some(padded))
        .await
        .expect("leading zeros are digits");
    assert_eq!(padded_page[0].id, given_page[0].id);
}
