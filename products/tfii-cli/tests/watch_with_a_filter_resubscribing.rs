//! `tfii watch QUERY` subscribes again, from a fresh snapshot, after falling
//! behind the daemon and after a change it could not read. Each time it
//! must send its query again: the client library keeps no filter, so a
//! subscription without it would silently widen the watch to every Thing.

#[path = "independent_doubles.rs"]
mod independent_doubles;

use std::time::Duration;

use independent_doubles::{
    IndependentConnector, Reply, empty_snapshot, perform, perform_slowly_within, subscribed,
};
use serde_json::{Value, json};
use tfii_cli::command_outcome::CommandOutcome;
use tfii_protocol::generated::Request;

const FILTER: &str = "kind:macos.window app:Notes";

/// Long enough for a flood to be written and read slowly.
const RESUBSCRIBE_BOUND: Duration = Duration::from_secs(30);

/// A change line the client cannot decode: the schema forbids an empty id.
const UNDECODABLE_LINE: &[u8] = b"{\"jsonrpc\":\"2.0\",\"method\":\"changes.event\",\
    \"params\":{\"sequence\":1,\"change\":{\"change\":\"removed\",\"id\":\"\"}}}\n";

/// The parameters of each subscription the daemon received, as JSON.
fn subscription_parameters(received: &[Request]) -> Vec<Value> {
    received
        .iter()
        .filter(|request| matches!(request, Request::ChangesSubscribe { .. }))
        .map(|request| serde_json::to_value(request).expect("JSON")["params"].clone())
        .collect()
}

/// A daemon whose first subscription is answered by `first_feed`; the
/// second gets an empty snapshot, and then the daemon leaves.
fn daemon_misbehaving_once(
    first_feed: impl Fn(&Request) -> Vec<Reply> + Send + Sync + 'static,
) -> IndependentConnector {
    IndependentConnector::new(move |request, history| {
        let earlier_subscriptions = history
            .iter()
            .filter(|earlier| matches!(earlier, Request::ChangesSubscribe { .. }))
            .count();
        if earlier_subscriptions == 1 {
            first_feed(request)
        } else {
            subscribed(request, vec![empty_snapshot()], true)
        }
    })
}

fn assert_every_subscription_carried_the_filter(received: &[Request], why: &str) {
    assert_eq!(
        subscription_parameters(received),
        vec![json!({"query": FILTER}), json!({"query": FILTER})],
        "{why}"
    );
}

#[test]
fn watch_sends_its_query_again_when_it_resubscribes_after_falling_behind() {
    // Far more removals than the client's event queue holds, read slowly.
    let connector = daemon_misbehaving_once(|request| {
        let flood =
            (0..20_000).map(|index| json!({"change": "removed", "id": format!("n:{index}")}));
        subscribed(
            request,
            std::iter::once(empty_snapshot()).chain(flood).collect(),
            false,
        )
    })
    .on_its_own_thread();
    let received = std::sync::Arc::clone(&connector.received);
    let performed = perform_slowly_within(&["watch", FILTER], connector, RESUBSCRIBE_BOUND);
    assert!(
        performed.diagnostics.contains("fell behind"),
        "a lag must have been provoked: {}",
        performed.diagnostics
    );
    let received = received.lock().expect("lock").clone();
    assert_every_subscription_carried_the_filter(&received, "after a lag");
}

#[tokio::test]
async fn watch_sends_its_query_again_when_it_resubscribes_after_an_unreadable_change() {
    let connector = daemon_misbehaving_once(|request| {
        let mut replies = subscribed(request, vec![empty_snapshot()], false);
        replies.push(Reply::Raw(UNDECODABLE_LINE.to_vec()));
        replies
    });
    let performed =
        tokio::time::timeout(RESUBSCRIBE_BOUND, perform(&["watch", FILTER], &connector))
            .await
            .expect("watch ends when the daemon leaves");
    assert_eq!(performed.outcome, CommandOutcome::DaemonUnavailable);
    assert!(
        performed.diagnostics.contains("could not be read"),
        "{}",
        performed.diagnostics
    );
    assert_every_subscription_carried_the_filter(&connector.received(), "after an unreadable line");
}
