//! The relay between the extension and the daemon (section 10, WE8): what
//! it passes, what it adds and what ends it. Each test plays both the
//! extension, in native messages, and the daemon, in lines.

use std::time::Duration;

use serde_json::{Value, json};
use tfii_browser_native_host::native_messaging::{FrameRead, read_frame, write_frame};
use tfii_browser_native_host::relay::{RelayEnd, RelaySettings, relay};
use tfii_client::framing::{BoundedLineReader, LineRead};
use tfii_protocol::generated::PROTOCOL_VERSION;
use tokio::io::{AsyncWriteExt, DuplexStream, ReadHalf, WriteHalf};
use tokio::task::JoinHandle;

/// Long enough for any step of a local relay; a test waiting longer has
/// found the relay stuck.
const STEP_LIMIT: Duration = Duration::from_secs(5);

/// How long a test waits to be sure nothing more arrives.
const QUIET_PERIOD: Duration = Duration::from_millis(200);

const BROWSER_PROCESS_ID: u32 = 4242;

fn settings_with(browser_process_id: Option<u32>, maximum_bytes: usize) -> RelaySettings {
    RelaySettings {
        provider_id: "browser-bridge".to_owned(),
        window_kind: "browser.window".to_owned(),
        tab_kind: "browser.tab".to_owned(),
        maximum_native_message_bytes: maximum_bytes,
        browser_process_id,
        welcome_deadline: STEP_LIMIT * 2,
    }
}

fn standard_settings() -> RelaySettings {
    settings_with(Some(BROWSER_PROCESS_ID), 1024 * 1024)
}

struct RelayUnderTest {
    extension: DuplexStream,
    daemon_lines: BoundedLineReader<ReadHalf<DuplexStream>>,
    daemon_writer: WriteHalf<DuplexStream>,
    running: JoinHandle<RelayEnd>,
    maximum_bytes: usize,
}

impl RelayUnderTest {
    fn start(settings: RelaySettings) -> Self {
        let (extension, host_extension_end) = tokio::io::duplex(1 << 16);
        let (daemon, host_daemon_end) = tokio::io::duplex(1 << 16);
        let maximum_bytes = settings.maximum_native_message_bytes;
        let running = tokio::spawn(async move {
            let (extension_input, extension_output) = tokio::io::split(host_extension_end);
            relay(
                extension_input,
                extension_output,
                host_daemon_end,
                &settings,
            )
            .await
        });
        let (daemon_reader, daemon_writer) = tokio::io::split(daemon);
        Self {
            extension,
            daemon_lines: BoundedLineReader::new(daemon_reader),
            daemon_writer,
            running,
            maximum_bytes,
        }
    }

    async fn extension_sends(&mut self, message: &Value) {
        let payload = serde_json::to_vec(message).expect("JSON");
        write_frame(&mut self.extension, &payload, usize::MAX)
            .await
            .expect("the relay reads");
    }

    async fn daemon_sends(&mut self, message: &Value) {
        let mut line = serde_json::to_vec(message).expect("JSON");
        line.push(b'\n');
        self.daemon_writer
            .write_all(&line)
            .await
            .expect("the relay reads");
    }

    /// Sends a message after this bridge's hello, and checks the daemon got
    /// the hello and nothing after it, and why the relay ended.
    /// Starts a relay, says the bridge's hello, and has the daemon welcome
    /// it, checking the welcome reached the extension.
    async fn welcomed(settings: RelaySettings) -> Self {
        let mut under_test = Self::start(settings);
        under_test
            .extension_sends(&provider_hello("browser-bridge"))
            .await;
        under_test.daemon_receives().await;
        under_test.daemon_sends(&welcome()).await;
        assert_eq!(under_test.extension_receives().await, Some(welcome()));
        under_test
    }

    async fn after_hello_is_refused_unsent(mut self, message: &Value, category: &'static str) {
        self.extension_sends(&provider_hello("browser-bridge"))
            .await;
        self.extension_sends(message).await;
        assert!(self.daemon_receives().await.is_some());
        assert_eq!(self.daemon_receives().await, None);
        assert_eq!(
            self.ended().await,
            RelayEnd::ExtensionMessageRefused(category)
        );
    }

    /// The Things of a snapshot the extension sends after its hello, as the
    /// daemon receives them.
    async fn relayed_snapshot_things(&mut self, things: &[Value]) -> Value {
        self.extension_sends(&provider_hello("browser-bridge"))
            .await;
        self.extension_sends(&snapshot(things)).await;
        self.daemon_receives().await;
        let relayed = self.daemon_receives().await.expect("the snapshot");
        relayed["params"]["things"].clone()
    }

    /// The next line the daemon receives, or `None` when the session closed.
    async fn daemon_receives(&mut self) -> Option<Value> {
        let read = tokio::time::timeout(STEP_LIMIT, self.daemon_lines.read_line())
            .await
            .expect("the relay wrote to the daemon in time")
            .expect("a duplex stream does not fail");
        match read {
            LineRead::Line(line) => Some(serde_json::from_slice(&line).expect("JSON")),
            LineRead::End => None,
            LineRead::Oversized => panic!("the relay wrote an oversized line"),
        }
    }

    /// The next native message the extension receives, or `None` when the
    /// host closed its side.
    async fn extension_receives(&mut self) -> Option<Value> {
        let read = tokio::time::timeout(
            STEP_LIMIT,
            read_frame(&mut self.extension, self.maximum_bytes),
        )
        .await
        .expect("the relay wrote to the extension in time")
        .expect("a duplex stream does not fail");
        match read {
            FrameRead::Message(payload) => Some(serde_json::from_slice(&payload).expect("JSON")),
            FrameRead::End => None,
            other => panic!("the relay wrote a broken frame: {other:?}"),
        }
    }

    async fn ended(self) -> RelayEnd {
        tokio::time::timeout(STEP_LIMIT, self.running)
            .await
            .expect("the relay ended in time")
            .expect("the relay did not panic")
    }

    async fn still_running_after_a_quiet_period(&mut self) -> bool {
        tokio::time::sleep(QUIET_PERIOD).await;
        !self.running.is_finished()
    }
}

fn protocol() -> Value {
    json!({"major": PROTOCOL_VERSION.major.get(), "minor": PROTOCOL_VERSION.minor.get()})
}

fn provider_hello(provider_id: &str) -> Value {
    json!({"jsonrpc": "2.0", "id": 1, "method": "hello", "params": {
        "role": "provider", "protocol": protocol(), "provider_id": provider_id,
        "display_name": "Browser bridge", "instance_label": "Firefox",
        "kinds": [
            {"kind": "browser.window", "continuity": "session"},
            {"kind": "browser.tab", "continuity": "session"}
        ],
        "can_focus": true}})
}

fn welcome() -> Value {
    json!({"jsonrpc": "2.0", "id": 1, "result": {"method": "hello", "protocol": protocol(),
        "session": {"role": "provider", "epoch": 7},
        "operations": ["provider.snapshot", "provider.changes", "provider.status", "goodbye"],
        "filter_fields": ["kind", "app", "provider"], "kinds": []}})
}

fn application() -> Value {
    json!({"bundle_identifier": "org.example.browser", "display_name": "Example"})
}

fn window_thing(anchors: Option<Value>) -> Value {
    let mut details = json!({"title": "A window", "kind": "browser.window",
        "application": application(), "focusable": {"state": "focusable"}});
    if let Some(anchors) = anchors {
        details["anchors"] = anchors;
    }
    json!({"local_id": "window-1", "details": details})
}

fn tab_thing() -> Value {
    json!({"local_id": "tab-2", "parent_local_id": "window-1", "details": {
        "title": "A tab", "kind": "browser.tab", "application": application(),
        "focusable": {"state": "focusable"},
        "metadata": [{"name": "url", "value": "https://example.org/", "searchable": true}]}})
}

fn snapshot(things: &[Value]) -> Value {
    json!({"jsonrpc": "2.0", "method": "provider.snapshot",
        "params": {"part": 0, "last": true, "things": things}})
}

fn changes(changes: &Value) -> Value {
    json!({"jsonrpc": "2.0", "method": "provider.changes", "params": {"changes": changes}})
}

fn bounds() -> Value {
    json!({"x": 10, "y": 20, "width": 800, "height": 600})
}

#[tokio::test]
async fn the_extensions_hello_reaches_the_daemon_as_one_line() {
    let mut under_test = RelayUnderTest::start(standard_settings());
    under_test
        .extension_sends(&provider_hello("browser-bridge"))
        .await;
    assert_eq!(
        under_test.daemon_receives().await,
        Some(provider_hello("browser-bridge"))
    );
    assert!(under_test.still_running_after_a_quiet_period().await);
}

#[tokio::test]
async fn a_first_message_that_is_not_a_hello_ends_the_relay_and_reaches_no_one() {
    let mut under_test = RelayUnderTest::start(standard_settings());
    under_test.extension_sends(&snapshot(&[])).await;
    assert_eq!(under_test.daemon_receives().await, None);
    assert_eq!(
        under_test.ended().await,
        RelayEnd::ExtensionMessageRefused("hello_not_first")
    );
}

#[tokio::test]
async fn a_hello_naming_another_provider_is_refused_before_the_daemon_sees_it() {
    let mut under_test = RelayUnderTest::start(standard_settings());
    under_test
        .extension_sends(&provider_hello("macos-windows"))
        .await;
    assert_eq!(under_test.daemon_receives().await, None);
    assert_eq!(
        under_test.ended().await,
        RelayEnd::ExtensionMessageRefused("hello_for_another_provider")
    );
}

#[tokio::test]
async fn a_consumer_hello_is_refused_so_the_extension_cannot_read_the_registry() {
    let mut under_test = RelayUnderTest::start(standard_settings());
    let consumer_hello = json!({"jsonrpc": "2.0", "id": 1, "method": "hello",
        "params": {"role": "consumer", "protocol": protocol(), "client_name": "extension"}});
    under_test.extension_sends(&consumer_hello).await;
    assert_eq!(under_test.daemon_receives().await, None);
    assert_eq!(
        under_test.ended().await,
        RelayEnd::ExtensionMessageRefused("hello_not_a_provider")
    );
}

#[tokio::test]
async fn a_consumer_request_after_the_hello_ends_the_relay_unsent() {
    let under_test = RelayUnderTest::start(standard_settings());
    let consumer_request = json!({"jsonrpc": "2.0", "id": 2,
        "method": "things.list", "params": {"limit": 10}});
    under_test
        .after_hello_is_refused_unsent(&consumer_request, "not_a_provider_message")
        .await;
}

#[tokio::test]
async fn a_second_hello_ends_the_relay_unsent() {
    let under_test = RelayUnderTest::start(standard_settings());
    under_test
        .after_hello_is_refused_unsent(&provider_hello("browser-bridge"), "second_hello")
        .await;
}

#[tokio::test]
async fn a_message_the_codec_refuses_ends_the_relay_unsent() {
    let mut under_test = RelayUnderTest::start(standard_settings());
    let mut unknown_field = provider_hello("browser-bridge");
    unknown_field["params"]["unexpected"] = json!(true);
    under_test.extension_sends(&unknown_field).await;
    assert_eq!(under_test.daemon_receives().await, None);
    assert_eq!(
        under_test.ended().await,
        RelayEnd::ExtensionMessageRefused("undecodable_message")
    );
}

#[tokio::test]
async fn a_frame_past_the_bound_ends_the_relay_unread() {
    let mut under_test = RelayUnderTest::start(settings_with(Some(BROWSER_PROCESS_ID), 4096));
    let mut oversized = provider_hello("browser-bridge");
    oversized["params"]["display_name"] = json!("x".repeat(5000));
    under_test.extension_sends(&oversized).await;
    assert_eq!(under_test.daemon_receives().await, None);
    assert_eq!(
        under_test.ended().await,
        RelayEnd::ExtensionFrameRefused("extension_frame_oversized")
    );
}

#[tokio::test]
async fn browser_windows_carry_the_browsers_process_id_and_tabs_do_not() {
    let mut under_test = RelayUnderTest::start(standard_settings());
    // The extension cannot know the process id, so one it sends is replaced.
    let window = window_thing(Some(json!({"bounds": bounds(), "process_id": 999})));
    let things = under_test
        .relayed_snapshot_things(&[window, tab_thing()])
        .await;
    assert_eq!(
        things[0]["details"]["anchors"],
        json!({"bounds": bounds(), "process_id": BROWSER_PROCESS_ID})
    );
    assert_eq!(things[1], tab_thing());
}

/// A tab carrying a position (protocol 0.3), as the extension sends each
/// tab's index in its window.
fn positioned_tab(position: Value) -> Value {
    let mut tab = tab_thing();
    tab["details"]["position"] = position;
    tab
}

#[tokio::test]
async fn a_tabs_position_reaches_the_daemon_unchanged() {
    let mut under_test = RelayUnderTest::start(standard_settings());
    let tab = positioned_tab(json!(3));
    let things = under_test
        .relayed_snapshot_things(&[window_thing(None), tab.clone()])
        .await;
    assert_eq!(things[1], tab);
}

#[tokio::test]
async fn a_position_the_schema_refuses_ends_the_relay_unsent() {
    for position in [
        json!(-1),
        json!(1.5),
        json!("3"),
        json!(9_007_199_254_740_992_u64),
    ] {
        RelayUnderTest::start(standard_settings())
            .after_hello_is_refused_unsent(
                &snapshot(&[positioned_tab(position)]),
                "undecodable_message",
            )
            .await;
    }
}

#[tokio::test]
async fn a_window_without_anchors_gains_the_process_id_alone() {
    let mut under_test = RelayUnderTest::start(standard_settings());
    let things = under_test
        .relayed_snapshot_things(&[window_thing(None)])
        .await;
    assert_eq!(
        things[0]["details"]["anchors"],
        json!({"process_id": BROWSER_PROCESS_ID})
    );
}

#[tokio::test]
async fn without_a_known_browser_process_id_one_the_extension_sent_is_removed() {
    let mut under_test = RelayUnderTest::start(settings_with(None, 1024 * 1024));
    let window = window_thing(Some(json!({"bounds": bounds(), "process_id": 999})));
    let things = under_test.relayed_snapshot_things(&[window]).await;
    // Bounds alone, with no process id to rule out other applications'
    // windows, would let the extension claim any window, so they go too.
    assert_eq!(things[0]["details"].get("anchors"), None);
}

#[tokio::test]
async fn windows_added_or_changed_later_carry_the_process_id_too() {
    let mut under_test = RelayUnderTest::start(standard_settings());
    under_test
        .extension_sends(&provider_hello("browser-bridge"))
        .await;
    under_test
        .extension_sends(&changes(&json!([
            {"change": "added", "thing": window_thing(None)},
            {"change": "changed", "thing": window_thing(None)},
            {"change": "removed", "local_id": "tab-2"}
        ])))
        .await;
    under_test.daemon_receives().await;
    let relayed = under_test.daemon_receives().await.expect("the changes");
    let relayed_changes = &relayed["params"]["changes"];
    for index in [0, 1] {
        assert_eq!(
            relayed_changes[index]["thing"]["details"]["anchors"],
            json!({"process_id": BROWSER_PROCESS_ID})
        );
    }
    assert_eq!(
        relayed_changes[2],
        json!({"change": "removed", "local_id": "tab-2"})
    );
}

#[tokio::test]
async fn the_welcome_and_a_focus_request_reach_the_extension_and_its_answer_returns() {
    let mut under_test = RelayUnderTest::welcomed(standard_settings()).await;
    let focus_request = json!({"jsonrpc": "2.0", "id": 1, "method": "provider.focus",
        "params": {"local_id": "tab-2"}});
    under_test.daemon_sends(&focus_request).await;
    assert_eq!(under_test.extension_receives().await, Some(focus_request));
    let answer = json!({"jsonrpc": "2.0", "id": 1,
        "result": {"method": "provider.focus", "outcome": {"result": "focused"}}});
    under_test.extension_sends(&answer).await;
    assert_eq!(under_test.daemon_receives().await, Some(answer));
}

#[tokio::test]
async fn a_refused_hello_reaches_the_extension_and_ends_the_relay() {
    let mut under_test = RelayUnderTest::start(standard_settings());
    under_test
        .extension_sends(&provider_hello("browser-bridge"))
        .await;
    under_test.daemon_receives().await;
    let refusal = json!({"jsonrpc": "2.0", "id": 1, "error": {"code": -32000,
        "message": "refused", "data": {"reason": "too_many_sessions"}}});
    under_test.daemon_sends(&refusal).await;
    assert_eq!(under_test.extension_receives().await, Some(refusal));
    assert_eq!(under_test.ended().await, RelayEnd::HelloRefused);
}

#[tokio::test]
async fn a_goodbye_is_passed_on_and_ends_the_relay() {
    let mut under_test = RelayUnderTest::start(standard_settings());
    under_test
        .extension_sends(&provider_hello("browser-bridge"))
        .await;
    let goodbye = json!({"jsonrpc": "2.0", "method": "goodbye", "params": {}});
    under_test.extension_sends(&goodbye).await;
    under_test.daemon_receives().await;
    assert_eq!(under_test.daemon_receives().await, Some(goodbye));
    assert_eq!(under_test.daemon_receives().await, None);
    assert_eq!(under_test.ended().await, RelayEnd::ExtensionSaidGoodbye);
}

#[tokio::test]
async fn the_browser_closing_the_port_closes_the_daemon_session() {
    let mut under_test = RelayUnderTest::start(standard_settings());
    under_test
        .extension_sends(&provider_hello("browser-bridge"))
        .await;
    under_test.daemon_receives().await;
    under_test
        .extension
        .shutdown()
        .await
        .expect("the test closes its side");
    assert_eq!(under_test.daemon_receives().await, None);
    assert_eq!(under_test.ended().await, RelayEnd::ExtensionClosed);
}

#[tokio::test]
async fn the_daemon_closing_the_session_ends_the_relay_and_closes_the_port() {
    let mut under_test = RelayUnderTest::start(standard_settings());
    under_test
        .extension_sends(&provider_hello("browser-bridge"))
        .await;
    under_test.daemon_receives().await;
    under_test
        .daemon_writer
        .shutdown()
        .await
        .expect("the test closes its side");
    assert_eq!(under_test.extension_receives().await, None);
    assert_eq!(under_test.ended().await, RelayEnd::DaemonClosed);
}

#[tokio::test]
async fn a_daemon_message_a_provider_never_receives_ends_the_relay_unsent() {
    let mut under_test = RelayUnderTest::start(standard_settings());
    under_test
        .extension_sends(&provider_hello("browser-bridge"))
        .await;
    under_test.daemon_receives().await;
    under_test
        .daemon_sends(&json!({"jsonrpc": "2.0", "method": "changes.event",
            "params": {"sequence": 1, "change": {"change": "removed", "id": "a:b"}}}))
        .await;
    assert_eq!(under_test.extension_receives().await, None);
    assert_eq!(
        under_test.ended().await,
        RelayEnd::DaemonMessageRefused("not_for_a_provider")
    );
}

#[tokio::test]
async fn a_daemon_message_too_large_for_a_native_message_ends_the_relay_uncut() {
    let mut under_test = RelayUnderTest::start(settings_with(Some(BROWSER_PROCESS_ID), 1024));
    under_test
        .extension_sends(&provider_hello("browser-bridge"))
        .await;
    under_test.daemon_receives().await;
    let mut large_welcome = welcome();
    let long_method = "m".repeat(64);
    large_welcome["result"]["operations"] = json!(vec![long_method; 32]);
    under_test.daemon_sends(&large_welcome).await;
    assert_eq!(under_test.extension_receives().await, None);
    assert_eq!(
        under_test.ended().await,
        RelayEnd::DaemonMessageRefused("daemon_message_past_native_bound")
    );
}

/// The bridge's hello with other kinds declared.
fn hello_with_kinds(kinds: Value) -> Value {
    let mut hello = provider_hello("browser-bridge");
    hello["params"]["kinds"] = kinds;
    hello
}

#[tokio::test]
async fn a_hello_declaring_other_kinds_than_the_bridges_is_refused_before_the_daemon_sees_it() {
    let window_kind = json!({"kind": "browser.window", "continuity": "session"});
    let tab_kind = json!({"kind": "browser.tab", "continuity": "session"});
    let other_kind = json!({"kind": "macos.window", "continuity": "session"});
    let durable_tab = json!({"kind": "browser.tab", "continuity": "durable"});
    for kinds in [
        json!([window_kind, tab_kind, other_kind]),
        json!([window_kind]),
        json!([window_kind, durable_tab]),
        json!([window_kind, window_kind]),
        json!([]),
    ] {
        let mut under_test = RelayUnderTest::start(standard_settings());
        under_test
            .extension_sends(&hello_with_kinds(kinds.clone()))
            .await;
        assert_eq!(under_test.daemon_receives().await, None, "{kinds}");
        assert_eq!(
            under_test.ended().await,
            RelayEnd::ExtensionMessageRefused("hello_kinds_not_the_bridges"),
            "{kinds}"
        );
    }
}

#[tokio::test]
async fn the_bridges_kinds_in_either_order_are_accepted() {
    let mut under_test = RelayUnderTest::start(standard_settings());
    let hello = hello_with_kinds(json!([
        {"kind": "browser.tab", "continuity": "session", "display_name": "Browser tab"},
        {"kind": "browser.window", "continuity": "session"}
    ]));
    under_test.extension_sends(&hello).await;
    assert_eq!(under_test.daemon_receives().await, Some(hello));
}

/// A Thing of another kind, posing as a window another provider reports.
fn thing_of_another_kind() -> Value {
    let mut thing = window_thing(Some(json!({"process_id": 1, "window_number": 77})));
    thing["details"]["kind"] = json!("macos.window");
    thing
}

#[tokio::test]
async fn a_snapshot_with_a_thing_of_another_kind_ends_the_relay_unsent() {
    let under_test = RelayUnderTest::start(standard_settings());
    let mixed = snapshot(&[window_thing(None), thing_of_another_kind()]);
    under_test
        .after_hello_is_refused_unsent(&mixed, "thing_of_another_kind")
        .await;
}

#[tokio::test]
async fn a_change_adding_a_thing_of_another_kind_ends_the_relay_unsent() {
    let under_test = RelayUnderTest::start(standard_settings());
    let changed = changes(&json!([{"change": "changed", "thing": thing_of_another_kind()}]));
    under_test
        .after_hello_is_refused_unsent(&changed, "thing_of_another_kind")
        .await;
}

#[tokio::test]
async fn every_anchor_the_extension_sends_on_a_tab_is_removed() {
    let mut under_test = RelayUnderTest::start(standard_settings());
    let mut tab = tab_thing();
    tab["details"]["anchors"] = json!({"process_id": 999, "window_number": 77,
        "window_title": "Bank", "bounds": bounds()});
    let things = under_test.relayed_snapshot_things(&[tab]).await;
    assert_eq!(things[0], tab_thing());
}

#[tokio::test]
async fn a_windows_number_and_title_from_the_extension_are_removed_and_only_its_bounds_kept() {
    let mut under_test = RelayUnderTest::start(standard_settings());
    let window = window_thing(Some(json!({"process_id": 999, "window_number": 77,
        "window_title": "Bank", "bounds": bounds()})));
    let things = under_test.relayed_snapshot_things(&[window]).await;
    assert_eq!(
        things[0]["details"]["anchors"],
        json!({"bounds": bounds(), "process_id": BROWSER_PROCESS_ID})
    );
}

#[tokio::test]
async fn a_daemon_request_after_the_welcome_other_than_focus_ends_the_relay_unsent() {
    let other_requests = [
        json!({"jsonrpc": "2.0", "id": 2, "method": "things.list", "params": {"limit": 10}}),
        json!({"jsonrpc": "2.0", "id": 2, "method": "providers.list", "params": {}}),
        json!({"jsonrpc": "2.0", "id": 2, "method": "hello", "params": {"role": "consumer",
            "protocol": protocol(), "client_name": "tfii"}}),
    ];
    for request in other_requests {
        let mut under_test = RelayUnderTest::welcomed(standard_settings()).await;
        under_test.daemon_sends(&request).await;
        assert_eq!(under_test.extension_receives().await, None, "{request}");
        assert_eq!(
            under_test.ended().await,
            RelayEnd::DaemonMessageRefused("not_for_a_provider"),
            "{request}"
        );
    }
}

#[tokio::test]
async fn a_daemon_that_never_answers_the_hello_ends_the_relay_at_the_welcome_deadline() {
    let mut settings = standard_settings();
    settings.welcome_deadline = Duration::from_millis(300);
    let mut under_test = RelayUnderTest::start(settings);
    under_test
        .extension_sends(&provider_hello("browser-bridge"))
        .await;
    assert!(under_test.daemon_receives().await.is_some());
    assert_eq!(under_test.extension_receives().await, None);
    assert_eq!(under_test.ended().await, RelayEnd::WelcomeTimedOut);
}

#[tokio::test]
async fn a_welcome_inside_the_deadline_keeps_the_relay_running_past_it() {
    let mut settings = standard_settings();
    settings.welcome_deadline = Duration::from_millis(300);
    let mut under_test = RelayUnderTest::welcomed(settings).await;
    tokio::time::sleep(Duration::from_millis(400)).await;
    assert!(under_test.still_running_after_a_quiet_period().await);
}
