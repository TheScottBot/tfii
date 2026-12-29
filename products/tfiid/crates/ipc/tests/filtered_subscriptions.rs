//! Filtered subscriptions (section 6, revision 22): a subscription may carry
//! a filter query in the search grammar. The daemon parses it once, refuses
//! an invalid one as search does, and then sends only the Things that match:
//! the snapshot holds the matches, a Thing that stops matching arrives as
//! removed, and one that starts matching arrives as added.
#![cfg(unix)]

mod common;

use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread;

use common::{BROWSER_LIKE, OWNED_MULTIPLE, start_daemon, start_daemon_with, test_bounds};
use serde_json::{Value, json};
use tfii_protocol::bounded::BoundedInteger;
use tfii_protocol::generated::{Anchors, ProvidedThing, ProviderChange};
use tfii_provider_contract::fixtures::{local_id, provided_thing, provider_hello};
use tfii_provider_contract::provider_double::{ProviderDouble, ProviderDoubleScript};
use tfii_provider_contract::raw_peer::{RawPeer, RawRead};
use tfii_provider_contract::waits::BACKSTOP;
use tfiid_ipc::configuration::DaemonBounds;
use tfiid_ipc::events::RefusalCategory;

/// A filtered subscription's request, as any client in any language sends it.
fn filtered_subscription_request(request_id: i64, query: &str) -> Value {
    json!({"jsonrpc": "2.0", "id": request_id, "method": "changes.subscribe",
        "params": {"query": query}})
}

/// Subscribes with `query`, checks the daemon accepted it, and returns the
/// peer with the snapshot's single part.
async fn subscribed_with_query(test: &common::TestDaemon, query: &str) -> (RawPeer, Value) {
    let mut peer = test.consumer_raw_after_hello().await;
    peer.send_json(&filtered_subscription_request(2, query))
        .await
        .expect("sent");
    let accepted = peer.expect_message().await;
    assert_eq!(
        accepted["result"]["method"], "changes.subscribe",
        "the filtered subscription was not accepted: {accepted}"
    );
    let snapshot = peer.expect_message().await;
    assert_eq!(snapshot["params"]["change"]["change"], "snapshot");
    assert_eq!(snapshot["params"]["change"]["last"], true);
    (peer, snapshot)
}

#[tokio::test]
async fn a_subscription_with_a_query_past_the_bound_is_refused_until_one_ends() {
    let bounds = DaemonBounds {
        maximum_filtered_subscriptions: 2,
        ..test_bounds()
    };
    let test = start_daemon_with(bounds, None);
    let (first, _) = subscribed_with_query(&test, "one").await;
    let (mut second, _) = subscribed_with_query(&test, "two").await;
    let mut third = test.consumer_raw_after_hello().await;
    let request = filtered_subscription_request(3, "three");
    third.send_json(&request).await.expect("sent");
    let refusal = third.expect_message().await;
    assert_eq!(refusal["error"]["data"]["reason"], "too_many_sessions");
    assert_eq!(
        test.daemon
            .counters()
            .refusals(RefusalCategory::FilteredSubscriptionsFull),
        1
    );
    // One without a query costs no search and is not counted.
    third
        .send_json(&json!({"jsonrpc": "2.0", "id": 4, "method": "changes.subscribe", "params": {}}))
        .await
        .expect("sent");
    assert_eq!(
        third.expect_message().await["result"]["method"],
        "changes.subscribe"
    );
    let _snapshot = third.expect_message().await;
    // A new query on the same connection takes its own place again.
    second
        .send_json(&filtered_subscription_request(5, "again"))
        .await
        .expect("sent");
    assert_eq!(
        second.expect_message().await["result"]["method"],
        "changes.subscribe"
    );
    let open = test.daemon.open_connections();
    drop(first);
    test.wait_for_open_connections(open - 1).await;
    third.send_json(&request).await.expect("sent");
    assert_eq!(
        third.expect_message().await["result"]["method"],
        "changes.subscribe"
    );
}

fn sorted_titles_in_snapshot(snapshot: &Value) -> Vec<String> {
    let mut titles: Vec<String> = snapshot["params"]["change"]["things"]
        .as_array()
        .expect("a snapshot holds a list of Things")
        .iter()
        .map(|thing| thing["details"]["title"].as_str().unwrap_or("").to_owned())
        .collect();
    titles.sort();
    titles
}

fn change_kind(event: &Value) -> &str {
    event["params"]["change"]["change"].as_str().unwrap_or("")
}

fn title_of_change(event: &Value) -> &str {
    event["params"]["change"]["thing"]["details"]["title"]
        .as_str()
        .unwrap_or("")
}

fn sequence_of(event: &Value) -> i64 {
    event["params"]["sequence"]
        .as_i64()
        .expect("every change event carries a sequence")
}

fn child_of(local: &str, title: &str, parent_local: &str) -> ProvidedThing {
    let mut child = provided_thing(local, title);
    child.parent_local_id = Some(local_id(parent_local));
    child
}

/// The id the daemon gave a Thing, read from a snapshot by its title.
fn id_in_snapshot(snapshot: &Value, title: &str) -> String {
    snapshot["params"]["change"]["things"]
        .as_array()
        .expect("a snapshot holds a list of Things")
        .iter()
        .find(|thing| thing["details"]["title"] == title)
        .and_then(|thing| thing["id"].as_str())
        .unwrap_or_else(|| panic!("no Thing titled {title} in {snapshot}"))
        .to_owned()
}

/// A daemon holding one Thing a query for invoices matches and one it does
/// not, both from one provider session.
async fn daemon_with_one_invoice_and_one_holiday() -> (common::TestDaemon, ProviderDouble) {
    let test = start_daemon();
    let double = test
        .provider(
            BROWSER_LIKE,
            "Firefox",
            &[
                ("tab-1", "Invoice for March"),
                ("tab-2", "Holiday photographs"),
            ],
        )
        .await
        .expect("session");
    test.wait_for_thing_count(2).await;
    (test, double)
}

#[tokio::test]
async fn a_filtered_snapshot_holds_only_the_things_the_query_matches() {
    let test = start_daemon();
    let _double = test
        .provider(
            BROWSER_LIKE,
            "Firefox",
            &[
                ("tab-1", "Invoice for March"),
                ("tab-2", "Holiday photographs"),
                ("tab-3", "Invoice for April"),
            ],
        )
        .await
        .expect("session");
    test.wait_for_thing_count(3).await;
    let (_peer, snapshot) = subscribed_with_query(&test, "invoice").await;
    assert_eq!(
        sorted_titles_in_snapshot(&snapshot),
        vec!["Invoice for April", "Invoice for March"]
    );
}

#[tokio::test]
async fn a_filter_of_fields_only_admits_what_the_fields_admit() {
    let test = start_daemon();
    let _double = test
        .provider(BROWSER_LIKE, "Firefox", &[("tab-1", "Anything at all")])
        .await
        .expect("session");
    test.wait_for_thing_count(1).await;
    let (_admitted_peer, admitted) = subscribed_with_query(&test, "provider:browser-like").await;
    assert_eq!(
        sorted_titles_in_snapshot(&admitted),
        vec!["Anything at all"]
    );
    let (_refused_peer, refused) = subscribed_with_query(&test, "provider:another").await;
    assert_eq!(sorted_titles_in_snapshot(&refused), Vec::<String>::new());
}

#[tokio::test]
async fn a_thing_that_stops_matching_arrives_as_removed_and_one_that_starts_arrives_as_added() {
    let (test, double) = daemon_with_one_invoice_and_one_holiday().await;
    let (mut peer, snapshot) = subscribed_with_query(&test, "invoice").await;
    let march_id = id_in_snapshot(&snapshot, "Invoice for March");

    // The matching Thing is retitled so that it no longer matches.
    double
        .send_changes(vec![ProviderChange::Changed {
            thing: provided_thing("tab-1", "Receipt for March"),
        }])
        .await
        .expect("sent");
    let stopped = peer.expect_message().await;
    assert_eq!(change_kind(&stopped), "removed", "{stopped}");
    assert_eq!(stopped["params"]["change"]["id"], march_id.as_str());
    assert!(sequence_of(&stopped) > sequence_of(&snapshot));

    // The other is retitled so that it starts to match.
    double
        .send_changes(vec![ProviderChange::Changed {
            thing: provided_thing("tab-2", "Invoice for the holiday"),
        }])
        .await
        .expect("sent");
    let started = peer.expect_message().await;
    assert_eq!(change_kind(&started), "added", "{started}");
    assert_eq!(title_of_change(&started), "Invoice for the holiday");
    assert!(sequence_of(&started) > sequence_of(&stopped));

    // A matching Thing that changes and still matches arrives as changed.
    double
        .send_changes(vec![ProviderChange::Changed {
            thing: provided_thing("tab-2", "Invoice for the long holiday"),
        }])
        .await
        .expect("sent");
    let still = peer.expect_message().await;
    assert_eq!(change_kind(&still), "changed", "{still}");
    assert_eq!(title_of_change(&still), "Invoice for the long holiday");
}

#[tokio::test]
async fn changes_to_things_that_never_match_are_not_sent() {
    let (test, double) = daemon_with_one_invoice_and_one_holiday().await;
    let (mut peer, _snapshot) = subscribed_with_query(&test, "invoice").await;
    double
        .send_changes(vec![
            ProviderChange::Changed {
                thing: provided_thing("tab-2", "Holiday photographs, sorted"),
            },
            ProviderChange::Added {
                thing: provided_thing("tab-3", "Weather"),
            },
            ProviderChange::Removed {
                local_id: local_id("tab-2"),
            },
        ])
        .await
        .expect("sent");
    // A matching addition after them is the next thing the subscriber reads.
    double
        .send_changes(vec![ProviderChange::Added {
            thing: provided_thing("tab-4", "Invoice for May"),
        }])
        .await
        .expect("sent");
    let next = peer.expect_message().await;
    assert_eq!(change_kind(&next), "added", "{next}");
    assert_eq!(title_of_change(&next), "Invoice for May");
}

/// A daemon holding a window titled "Quarterly accounts" and its tab
/// "Summary", which a query for the window matches through its parent.
async fn daemon_with_a_window_and_its_tab() -> (common::TestDaemon, ProviderDouble) {
    daemon_with_one_report_of(vec![
        provided_thing("window-1", "Quarterly accounts"),
        child_of("tab-1", "Summary", "window-1"),
    ])
    .await
}

/// A daemon whose one provider session reports `things` in one report
/// after its snapshot, so parents can be named before their children.
async fn daemon_with_one_report_of(
    things: Vec<ProvidedThing>,
) -> (common::TestDaemon, ProviderDouble) {
    daemon_bounded_with_one_report_of(test_bounds(), things).await
}

/// As [`daemon_with_one_report_of`], within `bounds`.
async fn daemon_bounded_with_one_report_of(
    bounds: DaemonBounds,
    things: Vec<ProvidedThing>,
) -> (common::TestDaemon, ProviderDouble) {
    let test = start_daemon_with(bounds, None);
    let double = test
        .provider(BROWSER_LIKE, "Firefox", &[])
        .await
        .expect("session");
    let count = things.len();
    double
        .send_changes(
            things
                .into_iter()
                .map(|thing| ProviderChange::Added { thing })
                .collect(),
        )
        .await
        .expect("sent");
    test.wait_for_thing_count(count).await;
    (test, double)
}

#[tokio::test]
async fn a_thing_matching_through_its_parent_follows_the_parent_title_untouched() {
    let (test, double) = daemon_with_a_window_and_its_tab().await;
    let (mut peer, snapshot) = subscribed_with_query(&test, "quarterly").await;
    assert_eq!(
        sorted_titles_in_snapshot(&snapshot),
        vec!["Quarterly accounts", "Summary"]
    );
    let summary_id = id_in_snapshot(&snapshot, "Summary");
    let window_id = id_in_snapshot(&snapshot, "Quarterly accounts");

    // Only the parent is reported; the child stops matching with it.
    double
        .send_changes(vec![ProviderChange::Changed {
            thing: provided_thing("window-1", "Yearly accounts"),
        }])
        .await
        .expect("sent");
    // The child is removed before its parent, deepest first, as in an
    // unfiltered feed.
    let first_removed = peer.expect_message().await;
    let second_removed = peer.expect_message().await;
    assert_eq!(change_kind(&first_removed), "removed", "{first_removed}");
    assert_eq!(change_kind(&second_removed), "removed", "{second_removed}");
    assert_eq!(first_removed["params"]["change"]["id"], summary_id.as_str());
    assert_eq!(second_removed["params"]["change"]["id"], window_id.as_str());

    // And the child starts matching again with its parent.
    double
        .send_changes(vec![ProviderChange::Changed {
            thing: provided_thing("window-1", "Quarterly accounts again"),
        }])
        .await
        .expect("sent");
    let first = peer.expect_message().await;
    let second = peer.expect_message().await;
    assert_eq!(change_kind(&first), "added", "{first}");
    assert_eq!(change_kind(&second), "added", "{second}");
    // The parent comes before its child, as in an unfiltered feed.
    assert_eq!(title_of_change(&first), "Quarterly accounts again");
    assert_eq!(title_of_change(&second), "Summary");
}

#[tokio::test]
async fn a_session_ending_removes_only_the_matching_things_it_held() {
    let (test, double) = daemon_with_one_invoice_and_one_holiday().await;
    let (mut peer, snapshot) = subscribed_with_query(&test, "invoice").await;
    let march_id = id_in_snapshot(&snapshot, "Invoice for March");
    double.goodbye().await;
    let removed = peer.expect_message().await;
    assert_eq!(change_kind(&removed), "removed", "{removed}");
    assert_eq!(removed["params"]["change"]["id"], march_id.as_str());
    // The holiday's removal, had it been told, would come before this.
    let _later = test
        .provider(BROWSER_LIKE, "Later", &[("tab-9", "Invoice for May")])
        .await
        .expect("session");
    let next = peer.expect_message().await;
    assert_eq!(change_kind(&next), "added", "{next}");
    assert_eq!(title_of_change(&next), "Invoice for May");
}

#[tokio::test]
async fn a_filtered_feed_numbers_its_own_events_by_one_from_a_snapshot_at_zero() {
    let (test, double) = daemon_with_one_invoice_and_one_holiday().await;
    // Changes before the subscription move the daemon's own feed along.
    double
        .send_changes(vec![ProviderChange::Changed {
            thing: provided_thing("tab-2", "Holiday photographs, sorted"),
        }])
        .await
        .expect("sent");
    let (mut peer, snapshot) = subscribed_with_query(&test, "invoice").await;
    assert_eq!(sequence_of(&snapshot), 0, "{snapshot}");
    // Changes the filter leaves out take no numbers.
    double
        .send_changes(vec![
            ProviderChange::Changed {
                thing: provided_thing("tab-2", "Holiday photographs, resorted"),
            },
            ProviderChange::Added {
                thing: provided_thing("tab-3", "Weather"),
            },
        ])
        .await
        .expect("sent");
    // One report sending two events numbers them one after the other.
    double
        .send_changes(vec![
            ProviderChange::Added {
                thing: provided_thing("tab-4", "Invoice for May"),
            },
            ProviderChange::Changed {
                thing: provided_thing("tab-1", "Receipt for March"),
            },
        ])
        .await
        .expect("sent");
    double
        .send_changes(vec![ProviderChange::Added {
            thing: provided_thing("tab-5", "Invoice for June"),
        }])
        .await
        .expect("sent");
    let mut numbers = Vec::new();
    for _ in 0..3 {
        numbers.push(sequence_of(&peer.expect_message().await));
    }
    assert_eq!(numbers, vec![1, 2, 3]);

    // A subscription made again on the connection starts again from zero.
    peer.send_json(&filtered_subscription_request(3, "invoice"))
        .await
        .expect("sent");
    let accepted = peer.expect_message().await;
    assert_eq!(accepted["result"]["method"], "changes.subscribe");
    let again = peer.expect_message().await;
    assert_eq!(change_kind(&again), "snapshot");
    assert_eq!(sequence_of(&again), 0);
}

#[tokio::test]
async fn events_for_things_matching_through_a_parent_are_numbered_one_by_one() {
    let (test, double) = daemon_with_a_window_and_its_tab().await;
    let (mut peer, _snapshot) = subscribed_with_query(&test, "quarterly").await;
    // One change to the parent removes both: two events, numbered 1 and 2.
    double
        .send_changes(vec![ProviderChange::Changed {
            thing: provided_thing("window-1", "Yearly accounts"),
        }])
        .await
        .expect("sent");
    let first = peer.expect_message().await;
    let second = peer.expect_message().await;
    assert_eq!((sequence_of(&first), sequence_of(&second)), (1, 2));
}

/// The kind and title, or id for a removal, of each of the next `count`
/// events.
async fn next_changes(peer: &mut RawPeer, count: usize) -> Vec<(String, String)> {
    let mut changes = Vec::new();
    for _ in 0..count {
        let event = peer.expect_message().await;
        let named = match change_kind(&event) {
            "removed" => event["params"]["change"]["id"]
                .as_str()
                .unwrap_or("")
                .to_owned(),
            _ => title_of_change(&event).to_owned(),
        };
        changes.push((change_kind(&event).to_owned(), named));
    }
    changes
}

fn named(kind: &str, name: &str) -> (String, String) {
    (kind.to_owned(), name.to_owned())
}

/// A window, its tab and the tab's own child, the window titled `window_title`.
async fn daemon_with_three_generations(window_title: &str) -> (common::TestDaemon, ProviderDouble) {
    daemon_with_one_report_of(vec![
        provided_thing("window-1", window_title),
        child_of("tab-1", "Summary", "window-1"),
        child_of("detail-1", "Detail", "tab-1"),
    ])
    .await
}

#[tokio::test]
async fn things_that_start_matching_arrive_parent_first_touched_or_not() {
    let (test, double) = daemon_with_three_generations("Yearly accounts").await;
    let (mut peer, snapshot) = subscribed_with_query(&test, "quarterly").await;
    assert_eq!(sorted_titles_in_snapshot(&snapshot), Vec::<String>::new());
    // The window and the grandchild are touched; the tab between them is not.
    double
        .send_changes(vec![
            ProviderChange::Changed {
                thing: provided_thing("window-1", "Quarterly accounts"),
            },
            ProviderChange::Changed {
                thing: child_of("detail-1", "Detail, revised", "tab-1"),
            },
        ])
        .await
        .expect("sent");
    assert_eq!(
        next_changes(&mut peer, 3).await,
        vec![
            named("added", "Quarterly accounts"),
            named("added", "Summary"),
            named("added", "Detail, revised"),
        ]
    );
}

#[tokio::test]
async fn things_that_stop_matching_or_go_are_removed_deepest_first() {
    let (test, double) = daemon_with_three_generations("Quarterly accounts").await;
    let (mut peer, snapshot) = subscribed_with_query(&test, "quarterly").await;
    let window_id = id_in_snapshot(&snapshot, "Quarterly accounts");
    let tab_id = id_in_snapshot(&snapshot, "Summary");
    let detail_id = id_in_snapshot(&snapshot, "Detail");
    // The window stops matching, the tab follows it untouched, and the
    // grandchild is removed by the report.
    double
        .send_changes(vec![
            ProviderChange::Changed {
                thing: provided_thing("window-1", "Yearly accounts"),
            },
            ProviderChange::Removed {
                local_id: local_id("detail-1"),
            },
        ])
        .await
        .expect("sent");
    assert_eq!(
        next_changes(&mut peer, 3).await,
        vec![
            named("removed", &detail_id),
            named("removed", &tab_id),
            named("removed", &window_id),
        ]
    );
}

/// One Thing at each level of a chain `levels` long, each the child of the
/// one before, titled by `title` and its level.
fn chain_of(levels: usize, title: &str) -> Vec<ProvidedThing> {
    (0..levels)
        .map(|level| {
            let local = format!("level-{level}");
            let title = format!("{title} {level}");
            match level {
                0 => provided_thing(&local, &title),
                _ => child_of(&local, &title, &format!("level-{}", level - 1)),
            }
        })
        .collect()
}

#[tokio::test]
async fn removals_stay_deepest_first_in_a_chain_deeper_than_search_follows() {
    // Search follows 64 parents; the five Things below that match only by
    // their own titles, so retitling all but the root leaves them unmatched.
    const LEVELS: usize = 70;
    // A queue that holds every event of the report, so that none lags.
    let bounds = DaemonBounds {
        subscriber_queue_events: LEVELS,
        ..test_bounds()
    };
    let (test, double) =
        daemon_bounded_with_one_report_of(bounds, chain_of(LEVELS, "alpha deep")).await;
    let (mut peer, snapshot) = subscribed_with_query(&test, "alpha").await;
    let mut report = chain_of(LEVELS, "plain deep");
    report[0] = provided_thing("level-0", "alpha root");
    double
        .send_changes(
            report
                .into_iter()
                .map(|thing| ProviderChange::Changed { thing })
                .collect(),
        )
        .await
        .expect("sent");
    let removals: Vec<(String, String)> = next_changes(&mut peer, LEVELS)
        .await
        .into_iter()
        .filter(|(kind, _)| kind == "removed")
        .collect();
    let deepest_first: Vec<(String, String)> = (65..LEVELS)
        .rev()
        .map(|level| {
            named(
                "removed",
                &id_in_snapshot(&snapshot, &format!("alpha deep {level}")),
            )
        })
        .collect();
    assert_eq!(removals, deepest_first);
}

/// A subscriber to quarterly holds `c` under `a` and `a` under `b`, and
/// `b` is not held. One report retitles `a` into an unmatched root, moves
/// `b` under `c` and removes `z`. Read from what the subscriber holds and
/// then from the registry, `a`'s parents run `b`, `c`, `a` again.
async fn changes_after_a_report_closing_a_cycle() -> Vec<(String, String)> {
    let (test, double) = daemon_with_one_report_of(vec![
        provided_thing("b", "plain b"),
        child_of("a", "quarterly a", "b"),
        child_of("c", "quarterly c", "a"),
        provided_thing("z", "quarterly z"),
    ])
    .await;
    let (mut peer, snapshot) = subscribed_with_query(&test, "quarterly").await;
    double
        .send_changes(vec![
            ProviderChange::Changed {
                thing: provided_thing("a", "plain a"),
            },
            ProviderChange::Removed {
                local_id: local_id("z"),
            },
            ProviderChange::Changed {
                thing: child_of("b", "plain b", "c"),
            },
        ])
        .await
        .expect("sent");
    let changes = next_changes(&mut peer, 3).await;
    vec![
        named("added", "plain b"),
        named("removed", &id_in_snapshot(&snapshot, "quarterly a")),
        named("removed", &id_in_snapshot(&snapshot, "quarterly z")),
    ]
    .into_iter()
    .zip(changes)
    .map(|(expected, sent)| {
        assert_eq!(sent, expected);
        sent
    })
    .collect()
}

#[test]
fn a_cycle_of_held_and_current_parents_ends_the_walk_rather_than_hang_the_daemon() {
    // The daemon runs on a runtime of its own thread, so that a hung
    // daemon fails this test within the bound instead of hanging it.
    let (finished, outcome) = mpsc::channel();
    thread::spawn(move || {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("a runtime");
        let changes = runtime.block_on(changes_after_a_report_closing_a_cycle());
        let _ = finished.send(changes);
    });
    match outcome.recv_timeout(BACKSTOP) {
        Ok(changes) => assert_eq!(changes.len(), 3),
        Err(RecvTimeoutError::Timeout) => {
            panic!("no events within {BACKSTOP:?}: the daemon hung")
        }
        Err(RecvTimeoutError::Disconnected) => {
            panic!("the events were not the ones expected; see the panic above")
        }
    }
}

/// A window anchored by window number 77, so that two providers' windows
/// with that number are one window (section 4).
fn anchored_window(local: &str, title: &str) -> ProvidedThing {
    let mut window = provided_thing(local, title);
    window.details.anchors = Some(Anchors {
        bounds: None,
        process_id: None,
        window_number: Some(BoundedInteger::new(77).expect("small")),
        window_title: None,
    });
    window
}

#[tokio::test]
async fn a_window_collapsing_into_a_richer_one_sends_the_richer_window_before_its_tab() {
    let test = start_daemon();
    let _generic = test
        .provider_with(ProviderDoubleScript::new(
            provider_hello(OWNED_MULTIPLE, "Windows"),
            vec![anchored_window("window-77", "Mozilla Firefox")],
        ))
        .await
        .expect("session");
    let bridge = test
        .provider_with(ProviderDoubleScript::new(
            provider_hello(BROWSER_LIKE, "Firefox"),
            vec![anchored_window("window-1", "Rich window")],
        ))
        .await
        .expect("session");
    test.wait_for_thing_count(2).await;
    let (mut peer, snapshot) = subscribed_with_query(&test, "mozilla").await;
    let generic_id = id_in_snapshot(&snapshot, "Mozilla Firefox");
    // A tab makes the bridge's window the richer one: the generic window
    // collapses into it, so the richer window starts matching untouched.
    bridge
        .send_changes(vec![ProviderChange::Added {
            thing: child_of("tab-1", "A tab", "window-1"),
        }])
        .await
        .expect("sent");
    assert_eq!(
        next_changes(&mut peer, 3).await,
        vec![
            named("added", "Rich window"),
            named("added", "A tab"),
            named("removed", &generic_id),
        ]
    );
}

/// The refusal a search gives for `query`, as the raw response.
async fn search_refusal(test: &common::TestDaemon, query: &str) -> Value {
    let mut peer = test.consumer_raw_after_hello().await;
    peer.send_json(
        &json!({"jsonrpc": "2.0", "id": 2, "method": "things.search",
        "params": {"query": query, "limit": 10}}),
    )
    .await
    .expect("sent");
    peer.expect_message().await
}

#[tokio::test]
async fn an_invalid_filter_query_is_refused_exactly_as_search_refuses_it() {
    let test = start_daemon();
    let _double = test
        .provider(BROWSER_LIKE, "Firefox", &[("tab-1", "Invoice for March")])
        .await
        .expect("session");
    test.wait_for_thing_count(1).await;
    for invalid_query in ["https://example.org", "colour:red", "\"unclosed", "kind:"] {
        let searched = search_refusal(&test, invalid_query).await;
        assert_eq!(searched["error"]["data"]["reason"], "invalid_query");
        let mut peer = test.consumer_raw_after_hello().await;
        peer.send_json(&filtered_subscription_request(2, invalid_query))
            .await
            .expect("sent");
        let refused = peer.expect_message().await;
        assert_eq!(refused["id"], 2, "{refused}");
        assert_eq!(refused["error"]["code"], searched["error"]["code"]);
        assert_eq!(refused["error"]["data"], searched["error"]["data"]);
        assert_eq!(refused["error"]["message"], searched["error"]["message"]);
        // Nothing follows a refused subscription: the next message is the
        // answer to the next request, not a snapshot.
        peer.send_json(
            &json!({"jsonrpc": "2.0", "id": 3, "method": "providers.list",
            "params": {}}),
        )
        .await
        .expect("sent");
        let next = peer.expect_message().await;
        assert_eq!(next["id"], 3, "{invalid_query}: {next}");
    }
    assert_eq!(
        test.daemon
            .counters()
            .refusals(RefusalCategory::InvalidQuery),
        8,
        "each search and each subscription refused is counted once"
    );
}

#[tokio::test]
async fn a_refused_subscription_ends_the_earlier_one_on_the_connection() {
    let test = start_daemon();
    let double = test
        .provider(BROWSER_LIKE, "Firefox", &[("tab-1", "Invoice for March")])
        .await
        .expect("session");
    test.wait_for_thing_count(1).await;
    let (mut peer, _snapshot) = subscribed_with_query(&test, "invoice").await;
    peer.send_json(&filtered_subscription_request(3, "https://example.org"))
        .await
        .expect("sent");
    let refused = peer.expect_message().await;
    assert_eq!(refused["error"]["data"]["reason"], "invalid_query");
    double
        .send_changes(vec![ProviderChange::Added {
            thing: provided_thing("tab-2", "Invoice for April"),
        }])
        .await
        .expect("sent");
    test.wait_for_thing_count(2).await;
    // An event would wait in its subscriber's queue, or have been sent before
    // the answer to a request the client now makes.
    assert_eq!(
        test.daemon.largest_subscriber_queue(),
        0,
        "a client whose subscription was refused holds no subscription"
    );
    let answer = common::ask_for_providers(&mut peer, 4).await;
    assert_eq!(answer["id"], 4, "an event came instead: {answer}");
}

/// Adds `count` Things titled `title`, `tab-0` onwards, each in a report of
/// its own, so a subscriber that reads nothing falls behind.
async fn add_tabs_in_one_report_each(double: &ProviderDouble, count: usize, title: &str) {
    for index in 0..count {
        let tab = provided_thing(&format!("tab-{index}"), title);
        double
            .send_changes(vec![ProviderChange::Added { thing: tab }])
            .await
            .expect("sent");
    }
}

#[tokio::test]
async fn a_filtered_subscriber_that_falls_behind_gets_a_fresh_snapshot_of_only_the_matches() {
    let test = start_daemon();
    let _other = test
        .provider(OWNED_MULTIPLE, "Elsewhere", &[("other", "Elsewhere")])
        .await
        .expect("session");
    let double = test
        .provider(BROWSER_LIKE, "Firefox", &[])
        .await
        .expect("session");
    test.wait_for_thing_count(1).await;
    // A filter of fields only, so matching costs little however long the
    // titles that fill the socket's buffers are.
    let (mut slow, _snapshot) = subscribed_with_query(&test, "provider:browser-like").await;
    let long_title = "t".repeat(1000);
    let change_count = 400;
    add_tabs_in_one_report_each(&double, change_count, &long_title).await;
    test.wait_for_thing_count(change_count + 1).await;
    test.wait_for(|daemon| daemon.counters().resnapshots() >= 1)
        .await;
    // Changes queued before the lag may come first; the fresh snapshot
    // follows them.
    let mut last_number_sent = 0;
    let mut fresh_snapshot = loop {
        let RawRead::Message(event) = slow.read().await else {
            panic!("the connection ended before a fresh snapshot");
        };
        match change_kind(&event) {
            "added" => {
                assert_eq!(sequence_of(&event), last_number_sent + 1, "{event}");
                last_number_sent += 1;
            }
            "snapshot" => break Some(event),
            other => panic!("unexpected {other} change: {event}"),
        }
    };
    // The fresh snapshot carries the number of the last event sent, so the
    // numbering never jumps or falls across the lag.
    assert_eq!(
        fresh_snapshot.as_ref().map(sequence_of),
        Some(last_number_sent)
    );
    let mut snapshot_titles: Vec<String> = Vec::new();
    loop {
        let part = fresh_snapshot.take().expect("a part");
        snapshot_titles.extend(sorted_titles_in_snapshot(&part));
        if part["params"]["change"]["last"] == true {
            break;
        }
        fresh_snapshot = Some(slow.expect_message().await);
    }
    assert_eq!(snapshot_titles.len(), change_count);
    assert!(snapshot_titles.iter().all(|title| title == &long_title));
    double
        .send_changes(vec![ProviderChange::Added {
            thing: provided_thing("after-the-lag", "After the lag"),
        }])
        .await
        .expect("sent");
    let next = slow.expect_message().await;
    assert_eq!(title_of_change(&next), "After the lag");
    assert_eq!(sequence_of(&next), last_number_sent + 1);
}

#[tokio::test]
async fn a_subscription_without_a_query_still_carries_every_thing() {
    let test = start_daemon();
    let _double = test
        .provider(
            BROWSER_LIKE,
            "Firefox",
            &[
                ("tab-1", "Invoice for March"),
                ("tab-2", "Holiday photographs"),
            ],
        )
        .await
        .expect("session");
    test.wait_for_thing_count(2).await;
    let mut peer = test.consumer_raw_after_hello().await;
    peer.send_json(
        &json!({"jsonrpc": "2.0", "id": 2, "method": "changes.subscribe",
        "params": {}}),
    )
    .await
    .expect("sent");
    let accepted = peer.expect_message().await;
    assert_eq!(accepted["result"]["method"], "changes.subscribe");
    let snapshot = peer.expect_message().await;
    assert_eq!(
        sorted_titles_in_snapshot(&snapshot),
        vec!["Holiday photographs", "Invoice for March"]
    );
}
