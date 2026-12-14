//! Independent probes of the second round of WE5 (test-T5): the daemon lock
//! under racing, killed and hostile arrangements, the byte and place bounds
//! at exactly their values and one past, the line completion deadline
//! against a trickling peer and a slow but steady one, forged and reused
//! cursors, the event log behind a writer that never returns, and what each
//! role's welcome offers (section 11, datum 0.10).
#![cfg(unix)]

mod common;

use std::io::{BufRead, BufReader};
use std::os::unix::fs::{FileTypeExt, PermissionsExt};
use std::process::{Command, Stdio};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::Duration;

use common::{BROWSER_LIKE, OWNED_MULTIPLE, raw_provider_hello, start_daemon, start_daemon_with};
use serde_json::{Value, json};
use tfii_client::{CallError, ClientError, ConsumerClient, DaemonEndpoint};
use tfii_protocol::generated::{
    ChangesEventParams, ClientName, Cursor, ListLimit, MAX_MESSAGE_BYTES, ProviderChange,
    RefusalReason,
};
use tfii_provider_contract::fixtures::{ScratchDirectory, provided_thing, provider_id};
use tfii_provider_contract::raw_peer::RawRead;
use tfii_provider_contract::spawned_child::SpawnedChild;
use tfiid_ipc::clock::ManualClock;
use tfiid_ipc::configuration::{
    DaemonBounds, DaemonConfiguration, OwnedProviderTable, RecencyMode,
};
use tfiid_ipc::daemon::{Daemon, DaemonSettings};
use tfiid_ipc::events::{ConnectionRole, DaemonEvent, EventLog, RefusalCategory};
use tfiid_ipc::peer::{PeerUser, current_user};
use tfiid_ipc::subscription::{PushOutcome, SubscriberQueue};
use tfiid_ipc::transport::{BindError, UnixSocketListener};

/// The lock file's name beside the socket, as the transport names it.
const LOCK_FILE: &str = "tfiid.lock";

/// Set in the environment of the child test process that holds the daemon
/// lock until it is killed; it names the scratch home directory to bind in.
const LOCK_HOLDER_HOME: &str = "TFII_INDEPENDENT_LOCK_HOLDER_HOME";

/// The line the child writes once it holds the lock.
const LOCK_HELD_LINE: &str = "independent probe: the daemon lock is held";

fn single_thread_runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("a runtime")
}

/// Binds a listener in a runtime of its own and drops it at once, giving
/// only whether the bind succeeded and, if not, why.
fn bind_once(endpoint: &DaemonEndpoint, user: PeerUser) -> Result<(), BindError> {
    single_thread_runtime().block_on(async { UnixSocketListener::bind(endpoint, user).map(drop) })
}

fn lock_path_of(endpoint: &DaemonEndpoint) -> std::path::PathBuf {
    endpoint.socket_directory().join(LOCK_FILE)
}

#[test]
fn a_second_daemon_is_refused_by_the_lock_even_after_the_first_ones_socket_is_deleted() {
    // The old probe connected to the socket; the lock must refuse a second
    // daemon even when nothing answers there, or a deleted socket file
    // would let two daemons run.
    let scratch = ScratchDirectory::new();
    let endpoint = DaemonEndpoint::for_home_directory(scratch.path()).expect("short");
    let runtime = single_thread_runtime();
    runtime.block_on(async {
        let user = current_user().expect("own user");
        let first = UnixSocketListener::bind(&endpoint, user).expect("the first binds");
        std::fs::remove_file(endpoint.socket_path()).expect("the socket is deleted");
        assert!(matches!(
            UnixSocketListener::bind(&endpoint, user),
            Err(BindError::DaemonAlreadyListening)
        ));
        assert!(
            std::fs::symlink_metadata(endpoint.socket_path()).is_err(),
            "the refused daemon left a socket of its own"
        );
        drop(first);
        UnixSocketListener::bind(&endpoint, user).expect("the lock is free once the first goes");
    });
}

/// Not a probe on its own: run as a child process by the killed daemon
/// probe, it binds and holds the lock until it is killed.
#[test]
fn lock_holding_child_process_for_the_killed_daemon_probe() {
    let Some(home) = std::env::var_os(LOCK_HOLDER_HOME) else {
        return;
    };
    let endpoint = DaemonEndpoint::for_home_directory(std::path::Path::new(&home)).expect("short");
    let runtime = single_thread_runtime();
    let _listener = runtime.block_on(async {
        UnixSocketListener::bind(&endpoint, current_user().expect("own user")).expect("binds")
    });
    println!("{LOCK_HELD_LINE}");
    // Killed long before this ends; the bound only keeps a stray child from
    // living on.
    std::thread::sleep(Duration::from_secs(60));
}

#[test]
fn a_daemon_killed_while_holding_the_lock_never_blocks_the_next_start() {
    let scratch = ScratchDirectory::new();
    let endpoint = DaemonEndpoint::for_home_directory(scratch.path()).expect("short");
    // Held so a failing assertion below stops the child too.
    let mut child = SpawnedChild::spawn(
        Command::new(std::env::current_exe().expect("the test binary"))
            .args([
                "--exact",
                "lock_holding_child_process_for_the_killed_daemon_probe",
                "--nocapture",
                "--test-threads=1",
            ])
            .env(LOCK_HOLDER_HOME, scratch.path())
            .stdout(Stdio::piped())
            .stderr(Stdio::null()),
    );
    let child_output = child.stdout.take().expect("piped");
    let holds_lock = BufReader::new(child_output)
        .lines()
        .map_while(Result::ok)
        .any(|line| line.contains(LOCK_HELD_LINE));
    assert!(holds_lock, "the child never took the lock");
    let user = single_thread_runtime().block_on(async { current_user().expect("own user") });
    assert!(matches!(
        bind_once(&endpoint, user),
        Err(BindError::DaemonAlreadyListening)
    ));
    // Killed with no chance to clean up: its socket and lock file stay.
    child.kill().expect("killed");
    child.wait().expect("reaped");
    assert!(lock_path_of(&endpoint).exists());
    assert!(
        std::fs::symlink_metadata(endpoint.socket_path())
            .expect("the dead daemon's socket")
            .file_type()
            .is_socket()
    );
    bind_once(&endpoint, user).expect("the next daemon starts over the stale lock and socket");
}

#[test]
fn a_link_or_a_directory_at_the_lock_path_is_refused_and_never_followed() {
    let scratch = ScratchDirectory::new();
    let endpoint = DaemonEndpoint::for_home_directory(scratch.path()).expect("short");
    let user = single_thread_runtime().block_on(async { current_user().expect("own user") });
    bind_once(&endpoint, user).expect("prepares the directory");
    let lock_path = lock_path_of(&endpoint);
    std::fs::remove_file(&lock_path).expect("the lock file is removed");
    std::fs::remove_file(endpoint.socket_path()).expect("the socket is removed");

    // A dangling link: following it would create a file elsewhere.
    let elsewhere = scratch.path().join("elsewhere");
    std::os::unix::fs::symlink(&elsewhere, &lock_path).expect("a link");
    assert!(bind_once(&endpoint, user).is_err());
    assert!(!elsewhere.exists(), "the link was followed");
    assert!(
        std::fs::symlink_metadata(endpoint.socket_path()).is_err(),
        "a socket was bound without the lock"
    );
    std::fs::remove_file(&lock_path).expect("the link is removed");

    std::fs::create_dir(&lock_path).expect("a directory");
    assert!(bind_once(&endpoint, user).is_err());
    assert!(lock_path.is_dir(), "the directory was disturbed");
}

#[test]
fn the_lock_file_is_private_to_the_user() {
    let scratch = ScratchDirectory::new();
    let endpoint = DaemonEndpoint::for_home_directory(scratch.path()).expect("short");
    let user = single_thread_runtime().block_on(async { current_user().expect("own user") });
    bind_once(&endpoint, user).expect("binds");
    let mode = std::fs::metadata(lock_path_of(&endpoint))
        .expect("the lock file")
        .permissions()
        .mode()
        & 0o777;
    assert_eq!(mode & 0o077, 0, "the lock file has mode {mode:o}");
}

/// The encoded bytes of the fixture Thing, as the daemon measures them.
fn encoded_size_of_thing(local: &str, title: &str) -> usize {
    serde_json::to_vec(&provided_thing(local, title))
        .expect("encodes")
        .len()
}

fn held_things(test: &common::TestDaemon) -> usize {
    test.daemon
        .live_sessions()
        .iter()
        .map(|session| session.thing_count)
        .sum()
}

/// Waits a little past a report so a refusal has time to show, then gives
/// how many Things are held.
async fn held_things_once_settled(test: &common::TestDaemon) -> usize {
    tokio::time::sleep(Duration::from_millis(200)).await;
    held_things(test)
}

#[tokio::test]
async fn a_session_at_exactly_its_byte_budget_keeps_every_thing_and_one_byte_less_keeps_one_fewer()
{
    let each = encoded_size_of_thing("a", "A");
    assert_eq!(each, encoded_size_of_thing("c", "C"));
    for (budget, kept) in [(3 * each, 3), (3 * each - 1, 2)] {
        let test = start_daemon_with(
            DaemonBounds {
                session_thing_bytes: budget,
                ..common::test_bounds()
            },
            None,
        );
        let _firefox = test
            .provider(
                BROWSER_LIKE,
                "Firefox",
                &[("a", "A"), ("b", "B"), ("c", "C")],
            )
            .await
            .expect("session");
        test.wait_for_session_count(1).await;
        assert_eq!(
            held_things_once_settled(&test).await,
            kept,
            "budget {budget}"
        );
        assert_eq!(
            test.daemon
                .counters()
                .refusals(RefusalCategory::SessionByteBudgetReached),
            u64::try_from(3 - kept).expect("small")
        );
    }
}

/// Bounds where one session may hold two Things and every session four.
fn two_per_session_four_in_all() -> DaemonBounds {
    DaemonBounds {
        maximum_things_per_session: 2,
        maximum_things_total: 4,
        ..common::test_bounds()
    }
}

#[tokio::test]
async fn things_one_session_could_not_keep_never_lock_other_providers_out_of_the_total() {
    let test = start_daemon_with(two_per_session_four_in_all(), None);
    // Four reported, two kept: the session's own bound refuses the rest.
    let _firefox = test
        .provider(
            BROWSER_LIKE,
            "Firefox",
            &[("a", "A"), ("b", "B"), ("c", "C"), ("d", "D")],
        )
        .await
        .expect("session");
    test.wait_for_thing_count(2).await;
    let _second = test
        .provider(OWNED_MULTIPLE, "Second", &[("e", "E")])
        .await
        .expect("session");
    test.wait_for_session_count(2).await;
    let held = held_things_once_settled(&test).await;
    assert_eq!(
        held,
        3,
        "two Things held of four allowed, yet the second provider's one was \
         refused; total bound refusals {}",
        test.daemon
            .counters()
            .refusals(RefusalCategory::TotalThingBoundReached)
    );
}

fn removal_event(sequence: i64) -> ChangesEventParams {
    serde_json::from_value(json!({
        "change": {"change": "removed", "id": "browser-like/x/1"},
        "sequence": sequence,
    }))
    .expect("a removal event")
}

#[test]
fn the_subscriber_queue_holds_exactly_its_byte_budget_and_lags_one_byte_past_it() {
    let queue = SubscriberQueue::new(100, 300);
    assert_eq!(queue.push(removal_event(1), 100), PushOutcome::Queued);
    assert_eq!(queue.push(removal_event(2), 200), PushOutcome::Queued);
    assert_eq!(queue.queued_bytes(), 300);
    assert_eq!(queue.push(removal_event(3), 1), PushOutcome::BecameLagging);
    // An event larger than the whole budget can never be queued, even into
    // an empty queue; the subscriber is brought up to date by a snapshot.
    queue.restart_after_lag();
    assert_eq!(
        queue.push(removal_event(4), 301),
        PushOutcome::BecameLagging
    );
}

fn consumer_refused_for_places(outcome: &Result<ConsumerClient, ClientError>) -> bool {
    matches!(
        outcome,
        Err(ClientError::Hello(CallError::Refused {
            reason: Some(RefusalReason::TooManySessions),
            ..
        }))
    )
}

#[tokio::test]
async fn with_the_proposed_bounds_fifty_six_consumers_fill_their_places_and_providers_still_get_in()
{
    let bounds = DaemonBounds::PROPOSED;
    assert_eq!(
        bounds.maximum_connections - bounds.reserved_provider_connections,
        56
    );
    let test = start_daemon_with(bounds, None);
    let mut consumers = Vec::new();
    for _ in 0..56 {
        consumers.push(test.consumer().await);
    }
    assert!(consumer_refused_for_places(&test.try_consumer().await));
    assert_eq!(
        test.daemon
            .counters()
            .refusals(RefusalCategory::ConsumerPlacesFull),
        1
    );
    // Every held place is a provider's: eight sessions get in.
    let mut providers = Vec::new();
    for index in 0..8 {
        providers.push(
            test.provider(BROWSER_LIKE, &format!("Browser {index}"), &[])
                .await
                .expect("a provider takes a held place"),
        );
    }
    test.wait_for_session_count(8).await;
    // Every place is now taken, by role or not.
    let mut past_every_place = test.raw_peer().await;
    assert_eq!(past_every_place.read().await, RawRead::Closed);
    assert_eq!(
        test.daemon
            .counters()
            .refusals(RefusalCategory::TooManyConnections),
        1
    );
    // A consumer that leaves frees a consumer's place, and only that.
    drop(consumers.pop());
    let mut welcomed = None;
    for _ in 0..100 {
        match test.try_consumer().await {
            Ok(consumer) => {
                welcomed = Some(consumer);
                break;
            }
            Err(_) => tokio::time::sleep(Duration::from_millis(10)).await,
        }
    }
    assert!(welcomed.is_some(), "the freed place was never given again");
    assert_eq!(test.session_count_of(BROWSER_LIKE), 8);
}

/// A `things.list` request as one line of exactly `length` bytes before its
/// line feed, padded with JSON whitespace.
fn listing_line_of_length(request_id: i64, length: usize) -> Vec<u8> {
    let compact = json!({"jsonrpc":"2.0","id":request_id,"method":"things.list",
        "params":{"limit":5}})
    .to_string();
    let padding = length - compact.len();
    let mut line = compact.as_bytes()[..compact.len() - 1].to_vec();
    line.extend(std::iter::repeat_n(b' ', padding));
    line.extend_from_slice(b"}\n");
    line
}

fn answered_listing(answer: &Value, request_id: i64) -> bool {
    answer["id"] == request_id && answer["result"]["method"] == "things.list"
}

#[tokio::test]
async fn a_full_four_mebibyte_line_sent_slowly_but_steadily_is_answered_and_each_line_has_its_own_deadline()
 {
    let test = start_daemon();
    let timeout = test.bounds.line_completion_timeout;
    let almost = timeout.saturating_sub(Duration::from_millis(1));
    let mut peer = test.consumer_raw_after_hello().await;
    let line = listing_line_of_length(21, MAX_MESSAGE_BYTES);
    let chunks: Vec<&[u8]> = line.chunks(64 * 1024).collect();
    peer.send_bytes(chunks[0]).await.expect("sent");
    assert!(test.clock.wait_for_sleeper(timeout).await);
    test.clock.advance(almost);
    for chunk in &chunks[1..] {
        peer.send_bytes(chunk).await.expect("sent");
        tokio::task::yield_now().await;
    }
    assert!(answered_listing(&peer.expect_message().await, 21));

    // A second line starts its own deadline: almost the whole timeout again
    // is still within it, and the last millisecond is not.
    peer.send_bytes(b"{\"jsonrpc\":").await.expect("sent");
    assert!(test.clock.wait_for_sleeper(timeout).await);
    test.clock.advance(almost);
    peer.send_bytes(br#""2.0","id":22,"method":"things.list","params":{"limit":5}}"#)
        .await
        .expect("sent");
    peer.send_bytes(b"\n").await.expect("sent");
    assert!(answered_listing(&peer.expect_message().await, 22));
    assert_eq!(
        test.daemon
            .counters()
            .refusals(RefusalCategory::LineNeverFinished),
        0
    );
}

/// A raw provider peer of `provider` that has said hello and been
/// welcomed, with its welcome.
async fn welcomed_raw_provider(
    test: &common::TestDaemon,
    provider: &str,
    label: &str,
) -> (tfii_provider_contract::raw_peer::RawPeer, Value) {
    let mut peer = test.raw_peer().await;
    peer.send_json(&raw_provider_hello(provider, label))
        .await
        .expect("sent");
    let welcome = peer.expect_message().await;
    assert_eq!(welcome["result"]["method"], "hello", "{welcome}");
    (peer, welcome)
}

/// Trickles bytes of a line that never ends, one a second, and gives what
/// the peer reads once the deadline has passed.
async fn trickle_until_closed(
    test: &common::TestDaemon,
    peer: &mut tfii_provider_contract::raw_peer::RawPeer,
) -> RawRead {
    let timeout = test.bounds.line_completion_timeout;
    peer.send_bytes(b"{").await.expect("sent");
    assert!(test.clock.wait_for_sleeper(timeout).await);
    let seconds = timeout.as_secs();
    for _ in 1..seconds {
        test.clock.advance(Duration::from_secs(1));
        // Each fresh byte must not move the deadline on.
        peer.send_bytes(b" ").await.expect("still open");
        tokio::task::yield_now().await;
    }
    test.clock.advance(Duration::from_secs(1));
    peer.read().await
}

#[tokio::test]
async fn a_consumer_trickling_a_line_is_closed_at_the_deadline_counted_from_its_first_byte() {
    let test = start_daemon();
    let mut peer = test.consumer_raw_after_hello().await;
    assert_eq!(
        trickle_until_closed(&test, &mut peer).await,
        RawRead::Closed
    );
    assert_eq!(
        test.daemon
            .counters()
            .refusals(RefusalCategory::LineNeverFinished),
        1
    );
}

#[tokio::test]
async fn a_provider_trickling_a_line_is_closed_at_the_deadline_and_its_session_ends() {
    let test = start_daemon();
    let (mut peer, _) = welcomed_raw_provider(&test, BROWSER_LIKE, "Trickle").await;
    test.wait_for_session_count(1).await;
    assert_eq!(
        trickle_until_closed(&test, &mut peer).await,
        RawRead::Closed
    );
    test.wait_for_session_count(0).await;
    assert_eq!(
        test.daemon
            .counters()
            .refusals(RefusalCategory::LineNeverFinished),
        1
    );
}

fn cursor(text: &str) -> Cursor {
    Cursor::try_from(text.to_owned()).expect("within the cursor's schema bounds")
}

fn one() -> ListLimit {
    ListLimit::new_const(1)
}

fn invalid_cursor_refusal(
    outcome: &Result<(Vec<tfii_protocol::generated::Thing>, Option<Cursor>), CallError>,
) -> bool {
    matches!(outcome, Err(CallError::Refused { code: -32602, .. }))
}

#[tokio::test]
async fn forged_cursors_are_refused_and_counted_and_never_reach_past_the_listing() {
    let test = start_daemon();
    let _firefox = test
        .provider(
            BROWSER_LIKE,
            "Firefox",
            &[("a", "A"), ("b", "B"), ("c", "C")],
        )
        .await
        .expect("session");
    test.wait_for_thing_count(3).await;
    let mut consumer = test.consumer().await;
    let (first_page, given) = consumer.list(one(), None).await.expect("listed");
    let given = given.expect("a cursor for the second page");
    let (generation, _) = given.split_once('.').expect("the documented form");
    let forgeries = [
        "1".to_owned(),
        "abc".to_owned(),
        generation.to_owned(),
        format!("{generation}."),
        ".1".to_owned(),
        format!("{generation}.1.1"),
        format!("{generation}.-1"),
        format!("{generation}.3"),
        format!("{generation}.99999999999999999999999"),
        "18446744073709551616.1".to_owned(),
        format!("-{generation}.1"),
        format!(" {generation}.1"),
        format!("{generation}.1 "),
        format!("{generation}\u{0}.1"),
        "\u{1F600}.1".to_owned(),
    ];
    for forged in &forgeries {
        let outcome = consumer.list(one(), Some(cursor(forged))).await;
        assert!(
            invalid_cursor_refusal(&outcome),
            "the forged cursor {forged:?} was not refused"
        );
    }
    assert_eq!(
        test.daemon
            .counters()
            .refusals(RefusalCategory::InvalidCursor),
        u64::try_from(forgeries.len()).expect("small")
    );
    // The connection still serves, and the cursor it was given still works.
    let (second_page, _) = consumer
        .list(one(), Some(given))
        .await
        .expect("the given cursor");
    assert_eq!(second_page.len(), 1);
    assert_ne!(second_page[0].id, first_page[0].id);
}

#[tokio::test]
async fn a_cursor_is_refused_after_a_title_changes_and_after_a_session_ends() {
    let test = start_daemon();
    let firefox = test
        .provider(BROWSER_LIKE, "Firefox", &[("a", "A"), ("b", "B")])
        .await
        .expect("session");
    let _second = test
        .provider(OWNED_MULTIPLE, "Second", &[("c", "C")])
        .await
        .expect("session");
    test.wait_for_thing_count(3).await;
    let mut consumer = test.consumer().await;

    let (_, before_title) = consumer.list(one(), None).await.expect("listed");
    firefox
        .send_changes(vec![ProviderChange::Changed {
            thing: provided_thing("a", "A renamed"),
        }])
        .await
        .expect("sent");
    // Poll until the change shows, then reuse the old cursor.
    let mut renamed = false;
    for _ in 0..100 {
        let (everything, _) = consumer
            .list(ListLimit::new_const(10), None)
            .await
            .expect("listed");
        if everything
            .iter()
            .any(|thing| thing.details.title.as_str() == "A renamed")
        {
            renamed = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert!(renamed);
    assert!(invalid_cursor_refusal(
        &consumer.list(one(), before_title).await
    ));

    let (_, before_end) = consumer.list(one(), None).await.expect("listed");
    firefox.goodbye().await;
    test.wait_for_thing_count(1).await;
    assert!(invalid_cursor_refusal(
        &consumer.list(one(), before_end).await
    ));
    assert_eq!(
        test.daemon
            .counters()
            .refusals(RefusalCategory::InvalidCursor),
        2
    );
}

/// An event log whose first write signals and then blocks until released,
/// as a stderr nobody reads, and that counts every write it makes.
struct StuckEventLog {
    entered: Mutex<Option<Sender<()>>>,
    released: Mutex<bool>,
    release: Condvar,
    written: Mutex<usize>,
}

impl StuckEventLog {
    fn new() -> (Arc<Self>, Receiver<()>) {
        let (entered, entry) = channel();
        let log = Arc::new(Self {
            entered: Mutex::new(Some(entered)),
            released: Mutex::new(false),
            release: Condvar::new(),
            written: Mutex::new(0),
        });
        (log, entry)
    }

    fn release(&self) {
        *self.released.lock().unwrap_or_else(PoisonError::into_inner) = true;
        self.release.notify_all();
    }

    fn written(&self) -> usize {
        *self.written.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl EventLog for StuckEventLog {
    fn write(&self, _event: &DaemonEvent) {
        if let Some(entered) = self
            .entered
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
        {
            let _ = entered.send(());
        }
        let released = self.released.lock().unwrap_or_else(PoisonError::into_inner);
        drop(
            self.release
                .wait_while(released, |released| !*released)
                .unwrap_or_else(PoisonError::into_inner),
        );
        *self.written.lock().unwrap_or_else(PoisonError::into_inner) += 1;
    }
}

async fn connect_and_list(endpoint: &DaemonEndpoint) {
    let mut consumer =
        ConsumerClient::connect(endpoint, ClientName::try_from("stuck").expect("short"))
            .await
            .expect("the daemon still welcomes");
    consumer
        .providers()
        .await
        .expect("the daemon still answers");
}

#[tokio::test]
async fn behind_a_stuck_event_log_the_daemon_serves_on_and_drops_exactly_what_the_queue_cannot_hold()
 {
    const QUEUE: usize = 3;
    const CONSUMERS: usize = 12;
    let scratch = ScratchDirectory::new();
    let endpoint = DaemonEndpoint::for_home_directory(scratch.path()).expect("short");
    let user = current_user().expect("own user");
    let (log, entry) = StuckEventLog::new();
    let enabled = vec![provider_id(OWNED_MULTIPLE), provider_id(BROWSER_LIKE)];
    let settings = DaemonSettings {
        event_log: log.clone(),
        clock: Arc::new(ManualClock::new()),
        daemon_user: user,
        bounds: DaemonBounds {
            event_log_queue_events: QUEUE,
            ..common::test_bounds()
        },
        owned_providers: OwnedProviderTable::default(),
        configuration: DaemonConfiguration::new(enabled.into_iter().collect(), RecencyMode::On)
            .expect("two distinct ids"),
    };
    let daemon = Arc::new(Daemon::new(settings).expect("settings the daemon takes"));
    let listener = UnixSocketListener::bind(&endpoint, user).expect("binds");
    let serving_daemon = Arc::clone(&daemon);
    let serving = tokio::spawn(async move { serving_daemon.serve(listener).await });
    // The first consumer's event reaches the writer, which then sticks.
    connect_and_list(&endpoint).await;
    entry
        .recv_timeout(Duration::from_secs(5))
        .expect("the writer took the first event");
    let started = std::time::Instant::now();
    for _ in 1..CONSUMERS {
        connect_and_list(&endpoint).await;
    }
    assert!(
        started.elapsed() < Duration::from_secs(2),
        "the daemon stalled"
    );
    let counters = daemon.counters();
    assert_eq!(
        counters.connections(ConnectionRole::Consumer),
        u64::try_from(CONSUMERS).expect("small"),
        "the counters lost events the log dropped"
    );
    assert_eq!(
        counters.events_dropped(),
        u64::try_from(CONSUMERS - 1 - QUEUE).expect("small")
    );
    log.release();
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    while log.written() < 1 + QUEUE && std::time::Instant::now() < deadline {
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    assert_eq!(log.written(), 1 + QUEUE);
    serving.abort();
}

#[tokio::test]
async fn a_consumers_welcome_offers_every_live_kind_once_and_forgets_those_of_ended_sessions() {
    let test = start_daemon();
    let (_firefox, _) = welcomed_raw_provider(&test, BROWSER_LIKE, "Firefox").await;
    let mut second_hello = raw_provider_hello(OWNED_MULTIPLE, "Second");
    second_hello["params"]["kinds"] = json!([
        {"kind":"browser.tab","continuity":"session"},
        {"kind":"app.window","continuity":"session"}
    ]);
    let mut second = test.raw_peer().await;
    second.send_json(&second_hello).await.expect("sent");
    let second_welcome = second.expect_message().await;
    assert_eq!(second_welcome["result"]["method"], "hello");
    test.wait_for_session_count(2).await;

    let mut consumer = test.raw_peer().await;
    consumer
        .send_json(&common::raw_consumer_hello(0, 1))
        .await
        .expect("sent");
    let welcome = consumer.expect_message().await;
    let kinds: Vec<&str> = welcome["result"]["kinds"]
        .as_array()
        .expect("kinds")
        .iter()
        .filter_map(|declaration| declaration["kind"].as_str())
        .collect();
    assert_eq!(kinds, vec!["browser.tab", "app.window"]);
    let operations = welcome["result"]["operations"].as_array().expect("listed");
    assert!(operations.iter().all(|operation| {
        !operation
            .as_str()
            .is_some_and(|name| name.starts_with("provider."))
    }));
    assert_eq!(
        welcome["result"]["filter_fields"],
        second_welcome["result"]["filter_fields"]
    );

    drop(second);
    test.wait_for_session_count(1).await;
    let mut later = test.raw_peer().await;
    later
        .send_json(&common::raw_consumer_hello(0, 1))
        .await
        .expect("sent");
    let later_kinds = later.expect_message().await["result"]["kinds"].clone();
    assert_eq!(
        later_kinds,
        json!([{"kind":"browser.tab","continuity":"session"}])
    );
}

#[tokio::test]
async fn a_provider_calling_a_consumers_operation_is_refused() {
    let test = start_daemon();
    let (mut peer, welcome) = welcomed_raw_provider(&test, BROWSER_LIKE, "Chromium").await;
    let offered = welcome["result"]["operations"].as_array().expect("listed");
    assert!(!offered.contains(&json!("things.list")));
    peer.send_json(&json!({"jsonrpc":"2.0","id":31,"method":"things.list","params":{"limit":5}}))
        .await
        .expect("sent");
    let answer = peer.expect_message().await;
    assert_eq!(answer["id"], 31);
    assert!(answer.get("error").is_some(), "answered {answer}");
}

#[tokio::test]
async fn a_refused_consumer_never_holds_a_place_once_gone() {
    // Each refused hello must give its place back, or a burst of refused
    // consumers would leave none for the next.
    let bounds = DaemonBounds {
        maximum_connections: 3,
        reserved_provider_connections: 1,
        ..common::test_bounds()
    };
    let test = start_daemon_with(bounds, None);
    let first = test.consumer().await;
    let _second = test.consumer().await;
    for _ in 0..5 {
        assert!(consumer_refused_for_places(&test.try_consumer().await));
    }
    drop(first);
    let mut welcomed = false;
    for _ in 0..100 {
        if test.try_consumer().await.is_ok() {
            welcomed = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert!(welcomed);
}

#[tokio::test]
async fn every_enabled_provider_is_listed_with_its_own_sessions_only() {
    let test = start_daemon();
    let _firefox = test
        .provider(BROWSER_LIKE, "Firefox", &[])
        .await
        .expect("session");
    test.wait_for_session_count(1).await;
    let mut consumer = test.consumer().await;
    let listed = consumer.providers().await.expect("listed");
    let sessions_of = |wanted: &str| {
        listed
            .iter()
            .find(|summary| summary.provider_id.as_str() == wanted)
            .map(|summary| summary.sessions.len())
    };
    assert_eq!(sessions_of(BROWSER_LIKE), Some(1));
    assert_eq!(sessions_of(OWNED_MULTIPLE), Some(0));
    assert_eq!(sessions_of(common::NOT_ENABLED), None);
    // Each enabled provider exactly once.
    assert_eq!(listed.len(), 3);
}

/// Titles of the Things held, sorted, from the daemon's own listing.
async fn held_titles(test: &common::TestDaemon) -> Vec<String> {
    tokio::time::sleep(Duration::from_millis(200)).await;
    let mut consumer = test.consumer().await;
    let (things, _) = consumer
        .list(ListLimit::new_const(1000), None)
        .await
        .expect("listed");
    let mut titles: Vec<String> = things
        .iter()
        .map(|thing| thing.details.title.as_str().to_owned())
        .collect();
    titles.sort();
    titles
}

fn titled_things(pairs: &[(&str, &str)]) -> Vec<tfii_protocol::generated::ProvidedThing> {
    pairs
        .iter()
        .map(|(local, title)| provided_thing(local, title))
        .collect()
}

fn total_refusals(test: &common::TestDaemon, category: RefusalCategory) -> u64 {
    test.daemon.counters().refusals(category)
}

/// A daemon with `bounds` and a Firefox session holding Things A and B.
async fn firefox_holding_a_and_b(
    bounds: DaemonBounds,
) -> (
    common::TestDaemon,
    tfii_provider_contract::provider_double::ProviderDouble,
) {
    let test = start_daemon_with(bounds, None);
    let firefox = test
        .provider(BROWSER_LIKE, "Firefox", &[("a", "A"), ("b", "B")])
        .await
        .expect("session");
    test.wait_for_thing_count(2).await;
    (test, firefox)
}

#[tokio::test]
async fn a_snapshot_replacing_every_thing_is_held_whole_when_it_fits_the_total() {
    // The old Things leave when the snapshot ends, so the new ones must not
    // be measured against them as well.
    let test = start_daemon_with(
        DaemonBounds {
            maximum_things_total: 4,
            ..common::test_bounds()
        },
        None,
    );
    let firefox = test
        .provider(
            BROWSER_LIKE,
            "Firefox",
            &[("a", "A"), ("b", "B"), ("c", "C")],
        )
        .await
        .expect("session");
    test.wait_for_thing_count(3).await;
    firefox
        .send_snapshot(titled_things(&[("d", "D"), ("e", "E"), ("f", "F")]))
        .await
        .expect("sent");
    assert_eq!(
        held_titles(&test).await,
        vec!["D", "E", "F"],
        "total bound refusals {}",
        total_refusals(&test, RefusalCategory::TotalThingBoundReached)
    );
}

#[tokio::test]
async fn a_snapshot_evicting_at_the_session_count_bound_still_answers_to_the_byte_budget() {
    let small = encoded_size_of_thing("a", "A");
    let (test, firefox) = firefox_holding_a_and_b(DaemonBounds {
        maximum_things_per_session: 2,
        session_thing_bytes: 2 * small + 100,
        ..common::test_bounds()
    })
    .await;
    let long_title = "L".repeat(1_000);
    firefox
        .send_snapshot(titled_things(&[("d", &long_title), ("e", &long_title)]))
        .await
        .expect("sent");
    let titles = held_titles(&test).await;
    let long_held = titles.iter().filter(|title| title.len() == 1_000).count();
    assert!(
        long_held <= 1,
        "{long_held} Things of {} bytes held under a session budget of {} bytes; \
         byte budget refusals {}",
        encoded_size_of_thing("d", &long_title),
        2 * small + 100,
        total_refusals(&test, RefusalCategory::SessionByteBudgetReached)
    );
}

#[tokio::test]
async fn a_session_ending_straight_after_a_batch_gives_every_place_back() {
    let test = start_daemon_with(
        DaemonBounds {
            maximum_things_total: 3,
            ..common::test_bounds()
        },
        None,
    );
    let firefox = test
        .provider(BROWSER_LIKE, "Firefox", &[("a", "A")])
        .await
        .expect("session");
    test.wait_for_thing_count(1).await;
    firefox
        .send_changes(vec![
            ProviderChange::Added {
                thing: provided_thing("b", "B"),
            },
            ProviderChange::Added {
                thing: provided_thing("c", "C"),
            },
        ])
        .await
        .expect("sent");
    firefox.end_unexpectedly().await;
    second_session_gets_all_three_places(&test).await;
}

#[tokio::test]
async fn two_sessions_racing_for_the_last_places_take_exactly_the_bound() {
    for _ in 0..20 {
        let test = start_daemon_with(
            DaemonBounds {
                maximum_things_total: 3,
                ..common::test_bounds()
            },
            None,
        );
        let (first, second) = tokio::join!(
            test.provider(BROWSER_LIKE, "Firefox", &[("a", "A"), ("b", "B")]),
            test.provider(OWNED_MULTIPLE, "Second", &[("c", "C"), ("d", "D")]),
        );
        let (_first, _second) = (first.expect("session"), second.expect("session"));
        test.wait_for_session_count(2).await;
        assert_eq!(held_titles(&test).await.len(), 3);
        assert_eq!(
            total_refusals(&test, RefusalCategory::TotalThingBoundReached),
            1
        );
    }
}

#[tokio::test]
async fn the_byte_total_across_sessions_holds_exactly_its_value_and_refuses_one_byte_past() {
    let each = encoded_size_of_thing("a", "A");
    for (budget, kept) in [(3 * each, 3), (3 * each - 1, 2)] {
        let test = start_daemon_with(
            DaemonBounds {
                maximum_thing_bytes_total: budget,
                ..common::test_bounds()
            },
            None,
        );
        let _firefox = test
            .provider(BROWSER_LIKE, "Firefox", &[("a", "A"), ("b", "B")])
            .await
            .expect("session");
        test.wait_for_thing_count(2.min(kept)).await;
        let _second = test
            .provider(OWNED_MULTIPLE, "Second", &[("c", "C"), ("d", "D")])
            .await
            .expect("session");
        test.wait_for_session_count(2).await;
        assert_eq!(held_titles(&test).await.len(), kept, "budget {budget}");
        assert_eq!(
            total_refusals(&test, RefusalCategory::TotalThingBytesReached),
            u64::try_from(4 - kept).expect("small")
        );
    }
}

#[tokio::test]
async fn a_change_growing_a_thing_past_the_byte_total_is_refused_and_the_old_one_kept() {
    let each = encoded_size_of_thing("a", "A");
    let (test, firefox) = firefox_holding_a_and_b(DaemonBounds {
        maximum_thing_bytes_total: 2 * each + 10,
        ..common::test_bounds()
    })
    .await;
    firefox
        .send_changes(vec![ProviderChange::Changed {
            thing: provided_thing("a", &"A".repeat(20)),
        }])
        .await
        .expect("sent");
    assert_eq!(held_titles(&test).await, vec!["A", "B"]);
    assert_eq!(
        total_refusals(&test, RefusalCategory::TotalThingBytesReached),
        1
    );
    // Within the total, the same kind of change is taken.
    firefox
        .send_changes(vec![ProviderChange::Changed {
            thing: provided_thing("a", &"A".repeat(5)),
        }])
        .await
        .expect("sent");
    assert_eq!(held_titles(&test).await, vec!["AAAAA", "B"]);
}

#[tokio::test]
async fn a_change_to_an_unreported_thing_is_refused_before_and_after_a_removal() {
    let test = start_daemon();
    let firefox = test
        .provider(BROWSER_LIKE, "Firefox", &[("a", "A"), ("b", "B")])
        .await
        .expect("session");
    test.wait_for_thing_count(2).await;
    let changed = |local: &str, title: &str| ProviderChange::Changed {
        thing: provided_thing(local, title),
    };
    let removed = |local: &str| ProviderChange::Removed {
        local_id: tfii_provider_contract::fixtures::local_id(local),
    };
    // Never reported at all.
    firefox
        .send_changes(vec![changed("ghost", "Ghost")])
        .await
        .expect("sent");
    // Changed and then removed in one batch: both are fine.
    firefox
        .send_changes(vec![changed("b", "B2"), removed("b")])
        .await
        .expect("sent");
    // Removed and then changed in one batch: the change is to a Thing the
    // session no longer has.
    firefox
        .send_changes(vec![removed("a"), changed("a", "A again")])
        .await
        .expect("sent");
    assert_eq!(held_titles(&test).await, Vec::<String>::new());
    assert_eq!(
        total_refusals(&test, RefusalCategory::ChangedThingNeverReported),
        2
    );
    // A Thing removed may be added again, and then changed.
    firefox
        .send_changes(vec![
            ProviderChange::Added {
                thing: provided_thing("a", "A back"),
            },
            changed("a", "A changed"),
        ])
        .await
        .expect("sent");
    assert_eq!(held_titles(&test).await, vec!["A changed"]);
    assert_eq!(
        total_refusals(&test, RefusalCategory::ChangedThingNeverReported),
        2
    );
}

/// Gives how many of three Things a second session is allowed once
/// `firefox` has reported, under a total of three Things.
async fn places_left_after(
    report: impl AsyncFnOnce(&tfii_provider_contract::provider_double::ProviderDouble),
) -> (usize, usize) {
    let test = start_daemon_with(
        DaemonBounds {
            maximum_things_total: 3,
            ..common::test_bounds()
        },
        None,
    );
    let firefox = test
        .provider(BROWSER_LIKE, "Firefox", &[])
        .await
        .expect("session");
    test.wait_for_session_count(1).await;
    report(&firefox).await;
    let held_by_firefox = held_titles(&test).await.len();
    let _second = test
        .provider(
            OWNED_MULTIPLE,
            "Second",
            &[("x", "X"), ("y", "Y"), ("z", "Z")],
        )
        .await
        .expect("session");
    test.wait_for_session_count(2).await;
    (
        held_by_firefox,
        held_titles(&test).await.len() - held_by_firefox,
    )
}

#[tokio::test]
async fn a_local_id_twice_in_one_snapshot_part_is_counted_as_the_registry_holds_it() {
    let (held, given_to_second) = places_left_after(async |firefox| {
        firefox
            .send_snapshot(titled_things(&[("e", "E first"), ("e", "E second")]))
            .await
            .expect("sent");
    })
    .await;
    assert_eq!(
        (held, given_to_second),
        (held, 3 - held),
        "the registry holds {held}, so the second session should get {}",
        3 - held
    );
}

#[tokio::test]
async fn a_local_id_added_twice_in_one_batch_is_counted_as_the_registry_holds_it() {
    let (held, given_to_second) = places_left_after(async |firefox| {
        firefox
            .send_changes(vec![
                ProviderChange::Added {
                    thing: provided_thing("e", "E first"),
                },
                ProviderChange::Added {
                    thing: provided_thing("e", "E second"),
                },
            ])
            .await
            .expect("sent");
    })
    .await;
    assert_eq!((held, given_to_second), (held, 3 - held));
}

#[tokio::test]
async fn a_thing_changed_then_removed_in_one_batch_gives_its_place_back() {
    let (held, given_to_second) = places_left_after(async |firefox| {
        firefox
            .send_snapshot(titled_things(&[("e", "E")]))
            .await
            .expect("sent");
        firefox
            .send_changes(vec![
                ProviderChange::Changed {
                    thing: provided_thing("e", "E changed"),
                },
                ProviderChange::Removed {
                    local_id: tfii_provider_contract::fixtures::local_id("e"),
                },
            ])
            .await
            .expect("sent");
    })
    .await;
    assert_eq!((held, given_to_second), (0, 3));
}

#[tokio::test]
async fn a_snapshot_cut_short_by_the_session_end_gives_every_place_back() {
    let test = start_daemon_with(
        DaemonBounds {
            maximum_things_total: 3,
            ..common::test_bounds()
        },
        None,
    );
    let firefox = raw_firefox_reporting(&test, &[("a", "A"), ("b", "B")], false).await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    drop(firefox);
    second_session_gets_all_three_places(&test).await;
}

#[tokio::test]
async fn a_thing_kept_and_then_refused_in_the_same_report_still_holds_its_place() {
    // The registry keeps the first version and refuses the second, of a
    // kind the hello never declared; the kept one must stay counted.
    let (held, given_to_second) = places_left_after(async |firefox| {
        firefox
            .send_changes(vec![
                ProviderChange::Added {
                    thing: provided_thing("e", "E kept"),
                },
                ProviderChange::Changed {
                    thing: tfii_provider_contract::fixtures::provided_thing_of_kind(
                        "e",
                        "E refused",
                        tfii_provider_contract::fixtures::UNDECLARED_KIND,
                    ),
                },
            ])
            .await
            .expect("sent");
    })
    .await;
    assert_eq!(
        (held, given_to_second),
        (1, 2),
        "the registry holds {held} Thing, yet the second session got {given_to_second} of 3 \
         places under a total of 3"
    );
}

#[tokio::test]
async fn a_thing_refused_at_the_session_bound_and_then_taken_after_a_removal_holds_its_place() {
    // At its bound of two, the session's first `added c` is refused; the
    // removal of a makes room, and the second `added c` is stored.
    let test = start_daemon_with(
        DaemonBounds {
            maximum_things_per_session: 2,
            maximum_things_total: 3,
            ..common::test_bounds()
        },
        None,
    );
    let firefox = test
        .provider(BROWSER_LIKE, "Firefox", &[("a", "A"), ("b", "B")])
        .await
        .expect("session");
    test.wait_for_thing_count(2).await;
    firefox
        .send_changes(vec![
            ProviderChange::Added {
                thing: provided_thing("c", "C refused"),
            },
            ProviderChange::Removed {
                local_id: tfii_provider_contract::fixtures::local_id("a"),
            },
            ProviderChange::Added {
                thing: provided_thing("c", "C taken"),
            },
        ])
        .await
        .expect("sent");
    assert_eq!(held_titles(&test).await, vec!["B", "C taken"]);
    let _second = test
        .provider(OWNED_MULTIPLE, "Second", &[("x", "X"), ("y", "Y")])
        .await
        .expect("session");
    test.wait_for_session_count(2).await;
    let held = held_titles(&test).await.len();
    assert_eq!(
        held,
        3,
        "{held} Things held under a total of 3; total bound refusals {}",
        total_refusals(&test, RefusalCategory::TotalThingBoundReached)
    );
}

/// Once every earlier session has gone, a second session reporting three
/// Things gets all three places under a total of three.
async fn second_session_gets_all_three_places(test: &common::TestDaemon) {
    test.wait_for_session_count(0).await;
    let _second = test
        .provider(
            OWNED_MULTIPLE,
            "Second",
            &[("x", "X"), ("y", "Y"), ("z", "Z")],
        )
        .await
        .expect("session");
    assert_eq!(held_titles(test).await, vec!["X", "Y", "Z"]);
}

/// Thing `e` titled "E" with a declared parent `a`: details equal to the
/// plain `e`, bytes larger by the parent field.
fn e_with_parent() -> tfii_protocol::generated::ProvidedThing {
    let mut thing = provided_thing("e", "E");
    thing.parent_local_id = Some(tfii_provider_contract::fixtures::local_id("a"));
    thing
}

/// Whether the daemon counts `e` at exactly `expected_e_bytes` after
/// `report`: with a byte total of A, that many bytes of `e`, and X, a second
/// session's X fits, and with one byte less it is refused.
async fn e_is_counted_at(
    expected_e_bytes: usize,
    report: impl AsyncFn(&tfii_provider_contract::provider_double::ProviderDouble),
) {
    let fixed = encoded_size_of_thing("a", "A") + encoded_size_of_thing("x", "X");
    for (spare, x_fits) in [(0, true), (1, false)] {
        let test = start_daemon_with(
            DaemonBounds {
                maximum_thing_bytes_total: fixed + expected_e_bytes - spare,
                ..common::test_bounds()
            },
            None,
        );
        let firefox = test
            .provider(BROWSER_LIKE, "Firefox", &[("a", "A"), ("e", "E")])
            .await
            .expect("session");
        test.wait_for_thing_count(2).await;
        report(&firefox).await;
        assert_eq!(
            x_of_a_second_session_fits(&test).await,
            x_fits,
            "e counted at other than {expected_e_bytes} bytes (with {spare} byte less)"
        );
    }
}

#[tokio::test]
async fn equal_details_with_a_parent_added_are_counted_at_the_new_bytes() {
    e_is_counted_at(
        encoded_size_of_thing_value(&e_with_parent()),
        async |firefox| {
            firefox
                .send_changes(vec![ProviderChange::Changed {
                    thing: e_with_parent(),
                }])
                .await
                .expect("sent");
        },
    )
    .await;
}

#[tokio::test]
async fn equal_details_kept_before_a_refused_version_are_counted_at_the_kept_bytes() {
    e_is_counted_at(
        encoded_size_of_thing_value(&e_with_parent()),
        async |firefox| {
            firefox
                .send_changes(vec![
                    ProviderChange::Changed {
                        thing: e_with_parent(),
                    },
                    ProviderChange::Changed {
                        thing: tfii_provider_contract::fixtures::provided_thing_of_kind(
                            "e",
                            "E",
                            tfii_provider_contract::fixtures::UNDECLARED_KIND,
                        ),
                    },
                ])
                .await
                .expect("sent");
        },
    )
    .await;
}

#[tokio::test]
async fn equal_details_offered_twice_are_counted_at_the_last_versions_bytes() {
    e_is_counted_at(encoded_size_of_thing("e", "E"), async |firefox| {
        firefox
            .send_changes(vec![
                ProviderChange::Changed {
                    thing: e_with_parent(),
                },
                ProviderChange::Changed {
                    thing: provided_thing("e", "E"),
                },
            ])
            .await
            .expect("sent");
    })
    .await;
}

fn encoded_size_of_thing_value(thing: &tfii_protocol::generated::ProvidedThing) -> usize {
    serde_json::to_vec(thing).expect("encodes").len()
}

#[tokio::test]
async fn a_change_that_only_reorders_json_keys_leaves_the_counted_bytes_alone() {
    let fixed = encoded_size_of_thing("a", "A") + encoded_size_of_thing("x", "X");
    let each = encoded_size_of_thing("e", "E");
    for (spare, x_fits) in [(0, true), (1, false)] {
        let test = start_daemon_with(
            DaemonBounds {
                maximum_thing_bytes_total: fixed + each - spare,
                ..common::test_bounds()
            },
            None,
        );
        let mut firefox = raw_firefox_reporting(&test, &[("a", "A"), ("e", "E")], true).await;
        // Every object's keys in the reverse of the order they encode in,
        // with spaces the encoder never writes.
        let reordered = concat!(
            r#"{ "params" : { "changes" : [ { "thing" : { "local_id" : "e", "details" : "#,
            r#"{ "title" : "E", "kind" : "double.thing", "focusable" : { "state" : "focusable" }, "#,
            r#""application" : { "display_name" : "Double", "#,
            r#""bundle_identifier" : "org.example.double" } } }, "change" : "changed" } ] }, "#,
            r#""method" : "provider.changes", "jsonrpc" : "2.0" }"#,
            "\n"
        );
        firefox
            .send_bytes(reordered.as_bytes())
            .await
            .expect("sent");
        assert_eq!(
            x_of_a_second_session_fits(&test).await,
            x_fits,
            "spare {spare}"
        );
    }
}

#[tokio::test]
async fn a_held_thing_whose_every_new_version_is_refused_keeps_its_old_bytes() {
    // No offered version matches what the registry kept, so the bytes from
    // before the report stand.
    e_is_counted_at(encoded_size_of_thing("e", "E"), async |firefox| {
        firefox
            .send_changes(vec![ProviderChange::Changed {
                thing: tfii_provider_contract::fixtures::provided_thing_of_kind(
                    "e",
                    "E refused for its kind, and much longer",
                    tfii_provider_contract::fixtures::UNDECLARED_KIND,
                ),
            }])
            .await
            .expect("sent");
    })
    .await;
}

/// A raw Firefox session of the fixture kind that has reported `things` as
/// snapshot part 0, the last part or not.
async fn raw_firefox_reporting(
    test: &common::TestDaemon,
    things: &[(&str, &str)],
    last: bool,
) -> tfii_provider_contract::raw_peer::RawPeer {
    let mut hello = raw_provider_hello(BROWSER_LIKE, "Firefox");
    hello["params"]["kinds"] = json!([{"kind": "double.thing", "continuity": "session"}]);
    let mut firefox = test.raw_peer().await;
    firefox.send_json(&hello).await.expect("sent");
    assert_eq!(firefox.expect_message().await["result"]["method"], "hello");
    firefox
        .send_json(
            &json!({"jsonrpc":"2.0","method":"provider.snapshot","params":{
            "part":0,"last":last,"things":titled_things(things)}}),
        )
        .await
        .expect("sent");
    firefox
}

/// With A and E held, whether a second session's X is taken.
async fn x_of_a_second_session_fits(test: &common::TestDaemon) -> bool {
    assert_eq!(held_titles(test).await, vec!["A", "E"]);
    let _second = test
        .provider(OWNED_MULTIPLE, "Second", &[("x", "X")])
        .await
        .expect("session");
    test.wait_for_session_count(2).await;
    held_titles(test).await.len() == 3
}
