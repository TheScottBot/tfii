//! How long a provider session may hold a set of Things and the one replacing
//! it: a snapshot over held Things must complete within the replacement
//! window, or the session is ended and holds nothing.
#![cfg(unix)]

mod common;

use common::{BROWSER_LIKE, TestDaemon, raw_provider_hello, start_daemon};
use serde_json::{Value, json};
use std::time::Duration;
use tfii_protocol::generated::ProvidedThing;
use tfii_provider_contract::fixtures::provided_thing_of_kind;
use tfii_provider_contract::raw_peer::{RawPeer, RawRead};
use tfiid_ipc::events::RefusalCategory;

const JUST_BEFORE: Duration = Duration::from_millis(1);

fn part(number: u32, last: bool, local_ids: &[&str]) -> Value {
    let things: Vec<ProvidedThing> = local_ids
        .iter()
        .map(|local_id| provided_thing_of_kind(local_id, local_id, "browser.tab"))
        .collect();
    json!({"jsonrpc":"2.0","method":"provider.snapshot",
        "params":{"part":number,"last":last,"things":things}})
}

/// Sends each snapshot part, and waits until the daemon has applied them.
async fn report(test: &TestDaemon, peer: &mut RawPeer, parts: &[Value]) {
    for sent in parts {
        peer.send_json(sent).await.expect("sent");
    }
    test.wait_until_raw_applied(peer).await;
}

/// A welcomed provider holding nothing yet.
async fn welcomed(test: &TestDaemon) -> RawPeer {
    let mut peer = test.raw_peer().await;
    peer.send_json(&raw_provider_hello(BROWSER_LIKE, "Firefox"))
        .await
        .expect("sent");
    peer.expect_message().await;
    peer
}

/// A provider holding one Thing from a finished snapshot.
async fn holding_one(test: &TestDaemon) -> RawPeer {
    let mut peer = welcomed(test).await;
    report(test, &mut peer, &[part(0, true, &["old"])]).await;
    peer
}

fn overruns(test: &TestDaemon) -> u64 {
    test.daemon
        .counters()
        .refusals(RefusalCategory::ReplacementNeverFinished)
}

/// The window closes on the peer's session once the clock has moved on `by`.
async fn assert_ended_after(test: &TestDaemon, peer: &mut RawPeer, by: Duration) {
    test.clock.advance(by);
    assert_eq!(peer.read().await, RawRead::Closed);
    assert_eq!(common::live_thing_count(&test.daemon), 0);
    assert_eq!(overruns(test), 1);
}

#[tokio::test]
async fn a_replacement_never_finished_ends_its_session_and_releases_everything() {
    let test = start_daemon();
    let mut peer = holding_one(&test).await;
    report(&test, &mut peer, &[part(0, false, &["new"])]).await;
    assert_eq!(common::live_thing_count(&test.daemon), 2);

    assert_ended_after(&test, &mut peer, test.bounds.replacement_window).await;

    // The provider comes back as after any other end.
    holding_one(&test).await;
    assert_eq!(common::live_thing_count(&test.daemon), 1);
}

#[tokio::test]
async fn neither_starting_again_nor_breaking_off_gives_a_replacement_more_time() {
    let test = start_daemon();
    let mut peer = holding_one(&test).await;
    report(&test, &mut peer, &[part(0, false, &["first"])]).await;
    test.clock
        .advance(test.bounds.replacement_window.saturating_sub(JUST_BEFORE));
    let started_again = part(0, false, &["second"]);
    let out_of_order = part(7, false, &["third"]);
    report(&test, &mut peer, &[started_again, out_of_order]).await;
    assert_eq!(overruns(&test), 0);

    assert_ended_after(&test, &mut peer, JUST_BEFORE).await;
}

#[tokio::test]
async fn a_replacement_finished_in_time_is_never_ended() {
    let test = start_daemon();
    let mut peer = holding_one(&test).await;
    report(&test, &mut peer, &[part(0, false, &["new"])]).await;
    test.clock
        .advance(test.bounds.replacement_window.saturating_sub(JUST_BEFORE));
    report(&test, &mut peer, &[part(1, true, &["newer"])]).await;

    test.clock.advance(test.bounds.replacement_window * 10);

    test.wait_until_raw_applied(&mut peer).await;
    assert_eq!(common::live_thing_count(&test.daemon), 2);
    assert_eq!(overruns(&test), 0);
}

#[tokio::test]
async fn a_first_snapshot_replaces_nothing_and_may_take_its_time() {
    let test = start_daemon();
    let mut peer = welcomed(&test).await;
    report(&test, &mut peer, &[part(0, false, &["one"])]).await;

    test.clock.advance(test.bounds.replacement_window * 10);

    report(&test, &mut peer, &[part(1, true, &["two"])]).await;
    assert_eq!(common::live_thing_count(&test.daemon), 2);
    assert_eq!(overruns(&test), 0);
}

#[tokio::test]
async fn a_provider_that_reads_no_answer_cannot_keep_the_window_open() {
    let test = start_daemon();
    let mut peer = holding_one(&test).await;
    report(&test, &mut peer, &[part(0, false, &["new"])]).await;
    // Requests a provider may not make, each answered, far more than a socket
    // holds, so the daemon is left part way through writing an answer.
    let request = b"{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"providers.list\",\"params\":{}}\n";
    let requests = request.repeat(20_000);
    tokio::select! {
        biased;
        _ = peer.send_bytes(&requests) => panic!("the daemon took every request"),
        writing = test.clock.wait_for_sleeper(test.bounds.write_timeout) => assert!(writing),
    }

    test.clock.advance(test.bounds.replacement_window);

    test.wait_for_session_count(0).await;
    assert_eq!(common::live_thing_count(&test.daemon), 0);
    assert_eq!(overruns(&test), 1);
}

#[tokio::test]
async fn a_snapshot_over_a_first_one_broken_off_is_a_replacement() {
    let test = start_daemon();
    let mut peer = welcomed(&test).await;
    let started = part(0, false, &["first"]);
    let started_again = part(0, false, &["second"]);
    report(&test, &mut peer, &[started, started_again]).await;
    assert_eq!(common::live_thing_count(&test.daemon), 2);

    assert_ended_after(&test, &mut peer, test.bounds.replacement_window).await;
}

/// A provider whose session was ended for replacing too long.
async fn overran(test: &TestDaemon) {
    let mut peer = holding_one(test).await;
    report(test, &mut peer, &[part(0, false, &["new"])]).await;
    assert_ended_after(test, &mut peer, test.bounds.replacement_window).await;
}

#[tokio::test]
async fn a_provider_that_comes_back_is_served_at_once_but_has_no_time_left_to_replace() {
    let test = start_daemon();
    overran(&test).await;

    let mut back = holding_one(&test).await;
    assert_eq!(common::live_thing_count(&test.daemon), 1);
    back.send_json(&part(0, false, &["new"]))
        .await
        .expect("sent");

    assert_eq!(back.read().await, RawRead::Closed);
    assert_eq!(overruns(&test), 2);
}

#[tokio::test]
async fn what_one_provider_id_spent_is_not_taken_from_another() {
    let test = start_daemon();
    overran(&test).await;

    let mut other = test.raw_peer().await;
    other
        .send_json(&raw_provider_hello(common::OWNED_MULTIPLE, "Windows"))
        .await
        .expect("sent");
    other.expect_message().await;
    report(&test, &mut other, &[part(0, true, &["old"])]).await;
    report(&test, &mut other, &[part(0, false, &["new"])]).await;

    assert_eq!(overruns(&test), 1);
}

/// Starts a replacement, and ends the session part way through it, with a
/// goodbye or only a closed connection.
async fn left_while_replacing(test: &TestDaemon, says_goodbye: bool) {
    let mut peer = holding_one(test).await;
    report(test, &mut peer, &[part(0, false, &["new"])]).await;
    test.clock.advance(test.bounds.replacement_window / 4);
    if says_goodbye {
        let goodbye = json!({"jsonrpc":"2.0","method":"goodbye","params":{}});
        peer.send_json(&goodbye).await.expect("sent");
    }
    drop(peer);
    test.wait_for_session_count(0).await;
}

/// A provider that comes back has its whole window for a replacement.
async fn assert_whole_window_again(test: &TestDaemon) {
    let overruns_before = overruns(test);
    let mut back = holding_one(test).await;
    report(test, &mut back, &[part(0, false, &["new"])]).await;
    assert!(test.clock.is_sleeping(test.bounds.replacement_window));
    assert_eq!(overruns(test), overruns_before);
}

#[tokio::test]
async fn a_session_that_ends_while_replacing_spends_no_more() {
    for says_goodbye in [true, false] {
        let test = start_daemon();
        left_while_replacing(&test, says_goodbye).await;
        // What it spent, a quarter of the window, has just worn off.
        test.clock.advance(test.bounds.replacement_window / 4 * 10);
        assert_whole_window_again(&test).await;
    }
}

#[tokio::test]
async fn a_session_that_overran_spends_no_more_once_it_is_ended() {
    let test = start_daemon();
    overran(&test).await;
    test.clock.advance(test.bounds.replacement_window * 10);
    assert_whole_window_again(&test).await;
}
