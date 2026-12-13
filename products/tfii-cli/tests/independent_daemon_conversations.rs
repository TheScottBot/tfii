//! Independent tests (T6): focus by query, list paging and watch, each
//! against a daemon that answers request by request, including the ways a
//! daemon can misbehave or go away.

#[path = "independent_doubles.rs"]
mod independent_doubles;

use independent_doubles::{
    IndependentConnector, Reply, answer, empty_snapshot, event, perform, perform_slowly_within,
    plain_thing, refuse, search_result_json, subscribed,
};
use serde_json::{Value, json};
use tfii_cli::command_outcome::CommandOutcome;
use tfii_protocol::generated::{RefusalReason, Request};

/// How long a watch test may take before it is failed rather than hung.
const WATCH_BOUND: std::time::Duration = std::time::Duration::from_secs(30);

fn focused_ids(connector: &IndependentConnector) -> Vec<String> {
    let mut focused = Vec::new();
    for request in connector.received() {
        if let Request::ThingsFocus { params, .. } = request {
            focused.push(params.id.to_string());
        }
    }
    focused
}

/// A daemon whose search gives `matches` Things and whose focus answers
/// `outcome`.
fn search_then_focus(matches: usize, outcome: Value) -> IndependentConnector {
    IndependentConnector::new(move |request, _| match request {
        Request::ThingsSearch { .. } => {
            let results: Vec<Value> = (0..matches)
                .map(|index| search_result_json(plain_thing(index), "Window"))
                .collect();
            answer(
                request,
                json!({"method": "things.search", "results": results}),
            )
        }
        Request::ThingsFocus { .. } => answer(
            request,
            json!({"method": "things.focus", "outcome": outcome}),
        ),
        _ => refuse(request, RefusalReason::InternalError, "not scripted"),
    })
}

#[tokio::test]
async fn focus_by_query_with_no_match_is_not_found_and_focuses_nothing() {
    let connector = search_then_focus(0, json!({"result": "focused"}));
    let performed = perform(&["focus", "--only-match", "x"], &connector).await;
    assert_eq!(performed.outcome, CommandOutcome::NotFound);
    assert_eq!(focused_ids(&connector), Vec::<String>::new());
}

#[tokio::test]
async fn focus_by_query_with_one_match_focuses_exactly_that_id() {
    let connector = search_then_focus(1, json!({"result": "focused"}));
    let performed = perform(&["focus", "--only-match", "x"], &connector).await;
    assert_eq!(performed.outcome, CommandOutcome::Success);
    assert_eq!(focused_ids(&connector), ["macos-windows:1:0"]);
}

#[tokio::test]
async fn focus_by_query_with_two_or_two_hundred_matches_is_ambiguous_lists_all_and_focuses_none() {
    for matches in [2, 3, 199, 200] {
        for machine in [false, true] {
            let connector = search_then_focus(matches, json!({"result": "focused"}));
            let arguments: &[&str] = if machine {
                &["--json", "focus", "--only-match", "x"]
            } else {
                &["focus", "--only-match", "x"]
            };
            let performed = perform(arguments, &connector).await;
            assert_eq!(performed.outcome, CommandOutcome::Ambiguous, "{matches}");
            assert_eq!(focused_ids(&connector), Vec::<String>::new(), "{matches}");
            assert_eq!(performed.output.lines().count(), matches, "{matches}");
            let at_least = performed.diagnostics.contains("at least");
            assert_eq!(
                at_least,
                matches == 200,
                "{matches}: {}",
                performed.diagnostics
            );
        }
    }
}

#[tokio::test]
async fn focus_by_query_asks_for_the_most_results_a_search_may_return() {
    let connector = search_then_focus(2, json!({"result": "focused"}));
    let _ = perform(&["focus", "--only-match", "x"], &connector).await;
    let limits: Vec<i64> = connector
        .received()
        .into_iter()
        .filter_map(|request| match request {
            Request::ThingsSearch { params, .. } => Some(params.limit.get()),
            _ => None,
        })
        .collect();
    assert_eq!(limits, [200]);
}

#[tokio::test]
async fn a_thing_that_vanishes_between_search_and_focus_is_not_found() {
    for vanished in [
        search_then_focus(1, json!({"result": "not_found"})),
        IndependentConnector::new(|request, _| match request {
            Request::ThingsSearch { .. } => answer(
                request,
                json!({"method": "things.search",
                    "results": [search_result_json(plain_thing(0), "Window")]}),
            ),
            _ => refuse(request, RefusalReason::NotFound, "gone"),
        }),
    ] {
        let performed = perform(&["focus", "--only-match", "x"], &vanished).await;
        assert_eq!(performed.outcome, CommandOutcome::NotFound, "{performed:?}");
        assert_eq!(focused_ids(&vanished), ["macos-windows:1:0"]);
    }
}

#[tokio::test]
async fn a_focus_the_daemon_times_out_is_focus_failed() {
    let connector = search_then_focus(1, json!({"result": "failed", "reason": "timed_out"}));
    let performed = perform(&["focus", "--only-match", "x"], &connector).await;
    assert_eq!(performed.outcome, CommandOutcome::FocusFailed);
    assert!(performed.diagnostics.contains("timed_out"), "{performed:?}");
}

#[tokio::test]
async fn a_focus_the_daemon_never_answers_ends_after_the_call_timeout_as_daemon_unavailable() {
    let connector = IndependentConnector::new(|request, _| match request {
        // Held: no answer, the connection kept open.
        Request::ThingsFocus { .. } => vec![],
        _ => refuse(request, RefusalReason::InternalError, "not scripted"),
    });
    let started = std::time::Instant::now();
    let performed = perform(&["focus", "a"], &connector).await;
    let waited = started.elapsed();
    assert_eq!(performed.outcome, CommandOutcome::DaemonUnavailable);
    assert!(waited >= std::time::Duration::from_secs(5), "{waited:?}");
    assert!(waited < std::time::Duration::from_secs(10), "{waited:?}");
    assert!(performed.diagnostics.contains("in time"), "{performed:?}");
}

/// A daemon listing `count` Things in pages of `page_size`, refusing the
/// page `refused_page` if given.
fn paging_daemon(
    count: usize,
    page_size: usize,
    refused_page: Option<usize>,
) -> IndependentConnector {
    IndependentConnector::new(move |request, _| match request {
        Request::ThingsList { params, .. } => {
            let page: usize = params.cursor.as_ref().map_or(0, |cursor| {
                cursor.trim_start_matches('c').parse().expect("ours")
            });
            if Some(page) == refused_page {
                return refuse(request, RefusalReason::NotFound, "the cursor has expired");
            }
            let things: Vec<Value> = (page * page_size..count.min((page + 1) * page_size))
                .map(plain_thing)
                .collect();
            let mut body = json!({"method": "things.list", "things": things});
            if (page + 1) * page_size < count {
                body["next_cursor"] = json!(format!("c{}", page + 1));
            }
            answer(request, body)
        }
        _ => refuse(request, RefusalReason::InternalError, "not scripted"),
    })
}

fn list_cursors(connector: &IndependentConnector) -> Vec<Option<String>> {
    connector
        .received()
        .into_iter()
        .filter_map(|request| match request {
            Request::ThingsList { params, .. } => {
                assert_eq!(params.limit.get(), 1000);
                Some(params.cursor.map(|cursor| cursor.to_string()))
            }
            _ => None,
        })
        .collect()
}

#[tokio::test]
async fn list_pages_through_an_empty_registry_one_page_and_each_page_boundary() {
    for (count, page_size, calls) in [
        (0, 1000, 1),
        (1, 1000, 1),
        (1000, 1000, 1),
        (1001, 1000, 2),
        (2000, 1000, 2),
        (7, 3, 3),
        (6, 3, 2),
    ] {
        let connector = paging_daemon(count, page_size, None);
        let performed = perform(&["list"], &connector).await;
        assert_eq!(performed.outcome, CommandOutcome::Success, "{count}");
        assert_eq!(performed.output.lines().count(), count, "{count}");
        assert_eq!(performed.diagnostics, "", "{count}");
        let cursors = list_cursors(&connector);
        assert_eq!(cursors.len(), calls, "{count}/{page_size}");
        assert_eq!(cursors[0], None);
        for (index, cursor) in cursors.iter().enumerate().skip(1) {
            assert_eq!(cursor.as_deref(), Some(format!("c{index}").as_str()));
        }
        // Every Thing once, in order.
        for (index, line) in performed.output.lines().enumerate() {
            assert!(line.starts_with(&format!("Window {index}\t")), "{line}");
        }
    }
}

#[tokio::test]
async fn a_cursor_refused_mid_paging_stops_with_a_listed_code_after_the_pages_already_shown() {
    let connector = paging_daemon(9, 3, Some(2));
    let performed = perform(&["--json", "list"], &connector).await;
    assert_eq!(performed.outcome, CommandOutcome::NotFound, "{performed:?}");
    assert_eq!(performed.output.lines().count(), 6);
    assert!(performed.diagnostics.contains("expired"), "{performed:?}");
}

#[tokio::test]
async fn a_daemon_that_leaves_mid_paging_is_daemon_unavailable() {
    let connector = IndependentConnector::new(|request, history| match request {
        Request::ThingsList { .. } if history.len() == 1 => answer(
            request,
            json!({"method": "things.list", "things": [plain_thing(0)], "next_cursor": "c1"}),
        ),
        _ => vec![Reply::Leave],
    });
    let performed = perform(&["list"], &connector).await;
    assert_eq!(performed.outcome, CommandOutcome::DaemonUnavailable);
    assert_eq!(performed.output.lines().count(), 1);
}

/// How many subscriptions `history` holds.
fn subscriptions_in(history: &[Request]) -> usize {
    history
        .iter()
        .filter(|earlier| matches!(earlier, Request::ChangesSubscribe { .. }))
        .count()
}

/// A daemon whose first subscription is answered by `first`, and every
/// later one with a fresh snapshot holding Window 42, after which it leaves.
fn first_then_fresh_snapshot(
    first: impl Fn(&Request) -> Vec<Reply> + Send + Sync + 'static,
) -> IndependentConnector {
    IndependentConnector::new(
        move |request, history| match (request, subscriptions_in(history)) {
            (Request::ChangesSubscribe { .. }, 1) => first(request),
            (Request::ChangesSubscribe { .. }, _) => subscribed(
                request,
                vec![json!({"change": "snapshot", "part": 0, "last": true,
                    "things": [plain_thing(42)]})],
                true,
            ),
            _ => refuse(request, RefusalReason::InternalError, "not scripted"),
        },
    )
}

/// A daemon that floods the change feed after the first subscription and
/// answers the second with a fresh snapshot, then leaves.
fn flooding_daemon(flood: usize) -> IndependentConnector {
    first_then_fresh_snapshot(move |request| {
        let flooded =
            (1..=flood).map(|index| json!({"change": "added", "thing": plain_thing(index)}));
        subscribed(
            request,
            std::iter::once(empty_snapshot()).chain(flooded).collect(),
            false,
        )
    })
}

#[test]
fn watch_that_falls_behind_says_so_once_and_starts_again_from_a_fresh_snapshot() {
    // Far more than the client's event queue holds, written while the
    // command's thread is held by a slow standard output.
    let connector = flooding_daemon(20_000).on_its_own_thread();
    let received = std::sync::Arc::clone(&connector.received);
    let performed = perform_slowly_within(&["watch"], connector, WATCH_BOUND);
    let subscriptions = received
        .lock()
        .expect("lock")
        .iter()
        .filter(|request| matches!(request, Request::ChangesSubscribe { .. }))
        .count();
    assert_eq!(subscriptions, 2, "a lag must have been provoked");
    assert_eq!(
        performed.diagnostics.matches("fell behind").count(),
        1,
        "{}",
        performed.diagnostics
    );
    assert_eq!(performed.outcome, CommandOutcome::DaemonUnavailable);
    // The fresh snapshot is the last thing shown.
    let tail: Vec<&str> = performed.output.lines().rev().take(2).collect();
    assert_eq!(tail[0], "snapshot complete", "{tail:?}");
    assert!(tail[1].starts_with("snapshot\tWindow 42\t"), "{tail:?}");
}

#[test]
fn watch_when_the_daemon_refuses_to_resubscribe_ends_with_a_listed_code() {
    let connector = IndependentConnector::new(|request, history| match request {
        Request::ChangesSubscribe { .. } if history.len() == 1 => {
            let removals =
                (1..20_000).map(|index| json!({"change": "removed", "id": format!("p:1:{index}")}));
            subscribed(
                request,
                std::iter::once(empty_snapshot()).chain(removals).collect(),
                false,
            )
        }
        _ => refuse(request, RefusalReason::TooManySessions, "no more"),
    })
    .on_its_own_thread();
    let performed = perform_slowly_within(&["watch"], connector, WATCH_BOUND);
    assert_eq!(
        performed.outcome,
        CommandOutcome::Failure,
        "{}",
        performed.diagnostics
    );
}

/// Guards the datum 0.15 finding of the first test round: a change event
/// line the client cannot decode is counted by `tfii-client` and skipped,
/// so `tfii watch` must say so rather than carry on with a picture that is
/// silently wrong.
#[tokio::test]
async fn watch_says_when_a_change_event_could_not_be_read() {
    let connector = IndependentConnector::new(|request, _| match request {
        Request::ChangesSubscribe { .. } => {
            let mut replies = subscribed(request, vec![empty_snapshot()], false);
            replies.push(Reply::Raw(
                b"{\"jsonrpc\":\"2.0\",\"method\":\"changes.event\",\"params\":{\"sequence\":1,\
                  \"change\":{\"change\":\"added\",\"thing\":{\"id\":\"\"}}}}\n"
                    .to_vec(),
            ));
            replies.push(event(
                2,
                json!({"change": "removed", "id": "macos-windows:1:1"}),
            ));
            replies.push(Reply::Leave);
            replies
        }
        _ => refuse(request, RefusalReason::InternalError, "not scripted"),
    });
    let performed = tokio::time::timeout(WATCH_BOUND, perform(&["watch"], &connector))
        .await
        .expect("watch ends when the daemon leaves");
    assert_eq!(performed.outcome, CommandOutcome::DaemonUnavailable);
    assert_eq!(
        performed.output,
        "snapshot complete\nremoved\tmacos-windows:1:1\n"
    );
    assert_eq!(
        performed.diagnostics.matches("could not be read").count(),
        1,
        "a skipped change event is reported once: {}",
        performed.diagnostics
    );
}

/// A change event line `tfii-client` cannot decode: an added Thing with an
/// empty id, which the schema forbids.
const UNREADABLE_CHANGE: &[u8] = b"{\"jsonrpc\":\"2.0\",\"method\":\"changes.event\",\
    \"params\":{\"sequence\":1,\"change\":{\"change\":\"added\",\"thing\":{\"id\":\"\"}}}}\n";

/// A daemon whose first subscription sends a snapshot, `before` removals,
/// an unreadable change, then `after` removals; every later subscription
/// gets a fresh snapshot holding Window 42, and then the daemon leaves.
fn unreadable_change_daemon(before: usize, after: usize) -> IndependentConnector {
    first_then_fresh_snapshot(move |request| {
        let removal = |index: usize| json!({"change": "removed", "id": format!("p:1:{index}")});
        let mut replies = subscribed(
            request,
            std::iter::once(empty_snapshot())
                .chain((0..before).map(removal))
                .collect(),
            false,
        );
        replies.push(Reply::Raw(UNREADABLE_CHANGE.to_vec()));
        replies.extend(
            (before..before + after)
                .map(|index| event(u64::try_from(index + 1000).expect("small"), removal(index))),
        );
        replies
    })
}

/// Many times over, with the unreadable line at different places: it is
/// said once, every readable change already received is shown, and watch
/// subscribes again and shows the fresh snapshot last.
#[tokio::test]
async fn watch_reports_an_unreadable_change_once_shows_what_arrived_and_starts_afresh() {
    for round in 0..300 {
        let before = round % 7;
        let after = (round / 7) % 5 + 1;
        let connector = unreadable_change_daemon(before, after);
        let performed = tokio::time::timeout(WATCH_BOUND, perform(&["watch"], &connector))
            .await
            .expect("watch subscribes again and ends when the daemon leaves");
        let subscriptions = connector
            .received()
            .iter()
            .filter(|request| matches!(request, Request::ChangesSubscribe { .. }))
            .count();
        let context = format!("round {round}: {performed:?}");
        assert_eq!(subscriptions, 2, "{context}");
        assert_eq!(
            performed.outcome,
            CommandOutcome::DaemonUnavailable,
            "{context}"
        );
        assert_eq!(
            performed.diagnostics.matches("could not be read").count(),
            1,
            "{context}"
        );
        let lines: Vec<&str> = performed.output.lines().collect();
        for index in 0..before + after {
            assert!(
                lines.contains(&format!("removed\tp:1:{index}").as_str()),
                "change {index} shown: {context}"
            );
        }
        assert_eq!(lines.last(), Some(&"snapshot complete"), "{context}");
        assert!(
            lines[lines.len() - 2].starts_with("snapshot\tWindow 42\t"),
            "{context}"
        );
    }
}

/// The same with the unreadable line the last thing before the daemon
/// leaves: said once, then the ending.
#[tokio::test]
async fn watch_reports_an_unreadable_change_followed_only_by_the_daemon_leaving() {
    for round in 0..100 {
        let connector = IndependentConnector::new(|request, _| {
            let mut replies = subscribed(request, vec![empty_snapshot()], false);
            replies.push(Reply::Raw(UNREADABLE_CHANGE.to_vec()));
            replies.push(Reply::Leave);
            replies
        });
        let performed =
            tokio::time::timeout(WATCH_BOUND, perform(&["--json", "watch"], &connector))
                .await
                .expect("watch ends when the daemon leaves");
        assert_eq!(
            performed.outcome,
            CommandOutcome::DaemonUnavailable,
            "{round}"
        );
        assert_eq!(
            performed.diagnostics.matches("could not be read").count(),
            1,
            "{round}: {}",
            performed.diagnostics
        );
        assert_eq!(performed.output.lines().count(), 1, "{round}");
    }
}

/// A request that cannot be written because the daemon closed the
/// connection right after the hello is daemon unavailable, like a
/// connection that ended (adopted after the first test round). Many times
/// over, since the write and the end of the stream race.
#[tokio::test]
async fn a_request_that_cannot_be_written_to_a_daemon_gone_after_the_hello_is_daemon_unavailable() {
    for round in 0..50 {
        for arguments in EVERY_COMMAND_AFTER_HELLO {
            let connector =
                IndependentConnector::new(|_, _| vec![Reply::Leave]).leaving_after_hello();
            let performed = perform(arguments, &connector).await;
            assert_eq!(
                performed.outcome,
                CommandOutcome::DaemonUnavailable,
                "{round} {arguments:?}: {performed:?}"
            );
            assert_eq!(connector.received().len(), 0, "{arguments:?}");
            assert_eq!(performed.output, "", "{arguments:?}");
        }
    }
}

/// A request the daemon never takes, its stream full because it stopped
/// reading, ends at the client's write timeout as daemon unavailable
/// (`WriteError::TimedOut`, added by T5 and mapped by T6).
#[tokio::test]
async fn a_request_the_daemon_never_takes_ends_at_the_write_timeout_as_daemon_unavailable() {
    for arguments in [&["list"][..], &["--json", "focus", "a"]] {
        let connector = IndependentConnector::new(|request, _| {
            refuse(request, RefusalReason::InternalError, "never reached")
        })
        .stalling_writes_after_hello();
        let started = std::time::Instant::now();
        let performed = tokio::time::timeout(WATCH_BOUND, perform(arguments, &connector))
            .await
            .expect("the write timeout ends the command");
        let waited = started.elapsed();
        assert_eq!(
            performed.outcome,
            CommandOutcome::DaemonUnavailable,
            "{arguments:?}: {performed:?}"
        );
        assert_eq!(connector.received().len(), 0, "{arguments:?}");
        assert_eq!(performed.output, "", "{arguments:?}");
        assert!(waited >= std::time::Duration::from_secs(4), "{waited:?}");
        assert!(waited < std::time::Duration::from_secs(12), "{waited:?}");
    }
}

/// Commands that send at least one request after the hello.
const EVERY_COMMAND_AFTER_HELLO: [&[&str]; 5] = [
    &["list"],
    &["search", "x"],
    &["focus", "a"],
    &["providers"],
    &["watch"],
];

#[tokio::test]
async fn a_successful_command_writes_nothing_to_standard_error() {
    let connector = search_then_focus(1, json!({"result": "focused"}));
    for arguments in [&["search", "x"][..], &["focus", "--only-match", "x"]] {
        let performed = perform(arguments, &connector).await;
        assert_eq!(performed.outcome, CommandOutcome::Success);
        assert_eq!(performed.diagnostics, "", "{arguments:?}");
    }
}
