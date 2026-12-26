//! The relay between the extension and the daemon (section 10, WE8): what
//! it passes, what it adds and what ends it. Each test plays both the
//! extension, in native messages, and the daemon, in lines.

use std::time::Duration;

use serde_json::{Value, json};
use tfii_browser_native_host::bridge_settings::{BridgeSettings, SettingsChannel};
use tfii_browser_native_host::native_messaging::{FrameRead, read_frame, write_frame};
use tfii_browser_native_host::relay::{
    RelayEnd, RelaySettings, SettingsFeed, relay, relay_with_settings,
};
use tfii_client::framing::{BoundedLineReader, LineRead};
use tfii_client::transport::ConnectError;
use tfii_protocol::generated::PROTOCOL_VERSION;
use tfii_provider_contract::waits::{HeldTime, within_backstop};
use tokio::io::{AsyncWriteExt, DuplexStream, ReadHalf, WriteHalf};
use tokio::sync::{oneshot, watch};
use tokio::task::JoinHandle;

/// The welcome deadline of a relay whose test is not about it.
const NEVER_REACHED: Duration = Duration::from_secs(3600);

/// The welcome deadline of a relay whose test moves the clock to it.
const WELCOME_DEADLINE: Duration = Duration::from_secs(10);

/// One tick of tokio's clock short of that deadline, and the tick itself.
const JUST_BEFORE_THE_DEADLINE: Duration = Duration::from_millis(9_999);
const ONE_TICK: Duration = Duration::from_millis(1);

const BROWSER_PROCESS_ID: u32 = 4242;

fn settings_with(browser_process_id: Option<u32>, maximum_bytes: usize) -> RelaySettings {
    RelaySettings {
        provider_id: "browser-bridge".to_owned(),
        window_kind: "browser.window".to_owned(),
        tab_kind: "browser.tab".to_owned(),
        maximum_native_message_bytes: maximum_bytes,
        browser_process_id,
        welcome_deadline: NEVER_REACHED,
    }
}

fn standard_settings() -> RelaySettings {
    settings_with(Some(BROWSER_PROCESS_ID), 1024 * 1024)
}

/// Sends the relay a message as the browser does.
async fn post(extension: &mut DuplexStream, message: &Value) {
    let payload = serde_json::to_vec(message).expect("JSON");
    write_frame(extension, &payload, usize::MAX)
        .await
        .expect("the relay reads");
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
        post(&mut self.extension, message).await;
    }

    async fn daemon_sends(&mut self, message: &Value) {
        let mut line = serde_json::to_vec(message).expect("JSON");
        line.push(b'\n');
        self.daemon_writer
            .write_all(&line)
            .await
            .expect("the relay reads");
    }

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

    /// Sends a message after this bridge's hello, and checks the daemon got
    /// the hello and nothing after it, and why the relay ended.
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
        let read = within_backstop("a line to the daemon", self.daemon_lines.read_line())
            .await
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
        let read = within_backstop(
            "a message to the extension",
            read_frame(&mut self.extension, self.maximum_bytes),
        )
        .await
        .expect("a duplex stream does not fail");
        match read {
            FrameRead::Message(payload) => Some(serde_json::from_slice(&payload).expect("JSON")),
            FrameRead::End => None,
            other => panic!("the relay wrote a broken frame: {other:?}"),
        }
    }

    async fn ended(self) -> RelayEnd {
        within_backstop("the relay to end", self.running)
            .await
            .expect("the relay did not panic")
    }

    /// The daemon has just come: takes the hello, never answers it, and
    /// moves the clock to the welcome deadline.
    async fn ends_at_the_welcome_deadline(mut self, time: &HeldTime) {
        assert!(self.daemon_receives().await.is_some());
        time.advance(JUST_BEFORE_THE_DEADLINE).await;
        self.still_relays().await;
        time.advance(ONE_TICK).await;
        assert_eq!(self.extension_receives().await, None);
        assert_eq!(self.ended().await, RelayEnd::WelcomeTimedOut);
    }

    /// Has the relay carry two messages to the daemon, so it still runs. A
    /// deadline that has passed ends it by the second: the first may already
    /// have been waiting when the deadline was looked at.
    async fn still_relays(&mut self) {
        for _ in 0..2 {
            let status = json!({"jsonrpc": "2.0", "method": "provider.status",
                "params": {"status": {"state": "healthy"}}});
            self.extension_sends(&status).await;
            assert_eq!(self.daemon_receives().await, Some(status));
        }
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
    under_test.still_relays().await;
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

fn settings_with_a_deadline_to_reach() -> RelaySettings {
    RelaySettings {
        welcome_deadline: WELCOME_DEADLINE,
        ..standard_settings()
    }
}

#[tokio::test(start_paused = true)]
async fn a_daemon_that_never_answers_the_hello_ends_the_relay_at_the_welcome_deadline() {
    let time = HeldTime::hold();
    let mut under_test = RelayUnderTest::start(settings_with_a_deadline_to_reach());
    under_test
        .extension_sends(&provider_hello("browser-bridge"))
        .await;
    under_test.ends_at_the_welcome_deadline(&time).await;
}

#[tokio::test(start_paused = true)]
async fn a_welcome_inside_the_deadline_keeps_the_relay_running_past_it() {
    let time = HeldTime::hold();
    let mut under_test = RelayUnderTest::welcomed(settings_with_a_deadline_to_reach()).await;
    time.advance(WELCOME_DEADLINE * 2).await;
    under_test.still_relays().await;
}

/// A relay whose daemon is not there yet.
struct WaitingRelay {
    extension: DuplexStream,
    daemon_comes: oneshot::Sender<Result<DuplexStream, ConnectError>>,
    change_settings: watch::Sender<BridgeSettings>,
    running: JoinHandle<RelayEnd>,
    maximum_bytes: usize,
}

impl WaitingRelay {
    /// Starts one, and checks the extension has its settings at once.
    async fn start(settings: RelaySettings) -> Self {
        let (extension, host_extension_end) = tokio::io::duplex(1 << 16);
        let (daemon_comes, connecting) = oneshot::channel();
        let (change_settings, receiver) = watch::channel(BridgeSettings::defaults());
        let maximum_bytes = settings.maximum_native_message_bytes;
        let running = tokio::spawn(async move {
            let (extension_input, extension_output) = tokio::io::split(host_extension_end);
            let feed = SettingsFeed {
                channel: SettingsChannel {
                    method: "bridge.settings".to_owned(),
                    major_version: 1,
                    minor_version: 0,
                },
                settings: receiver,
            };
            let connecting = async { connecting.await.expect("the test says what comes") };
            relay_with_settings(
                extension_input,
                extension_output,
                connecting,
                &settings,
                feed,
            )
            .await
        });
        let mut waiting = Self {
            extension,
            daemon_comes,
            change_settings,
            running,
            maximum_bytes,
        };
        let defaults = waiting.receives_settings().await;
        assert_eq!(defaults["index_private_windows"], json!(false));
        waiting
    }

    async fn receives_settings(&mut self) -> Value {
        let read = within_backstop(
            "the settings",
            read_frame(&mut self.extension, self.maximum_bytes),
        )
        .await
        .expect("a duplex stream does not fail");
        let FrameRead::Message(payload) = read else {
            panic!("not a message: {read:?}");
        };
        let message: Value = serde_json::from_slice(&payload).expect("JSON");
        assert_eq!(message["method"], "bridge.settings");
        message["params"].clone()
    }

    async fn extension_sends(&mut self, message: &Value) {
        post(&mut self.extension, message).await;
    }

    async fn ended(self) -> RelayEnd {
        within_backstop("the relay to end", self.running)
            .await
            .expect("the relay did not panic")
    }

    /// Changes the settings, and gives them as the extension has them.
    async fn settings_change(&mut self) -> Value {
        self.change_settings.send_replace(BridgeSettings {
            browser: None,
            configuration_problem: Some("a reason".to_owned()),
        });
        self.receives_settings().await
    }

    /// The relay is one task, which sends the settings and then reads what
    /// has come, before the test goes on. So once settings changed after a
    /// message have come, the message has been read.
    async fn has_read_all_that_was_sent(&mut self) {
        self.settings_change().await;
    }

    /// The daemon starts listening.
    fn met(self) -> RelayUnderTest {
        let (daemon, host_daemon_end) = tokio::io::duplex(1 << 16);
        assert!(self.daemon_comes.send(Ok(host_daemon_end)).is_ok());
        let (daemon_reader, daemon_writer) = tokio::io::split(daemon);
        RelayUnderTest {
            extension: self.extension,
            daemon_lines: BoundedLineReader::new(daemon_reader),
            daemon_writer,
            running: self.running,
            maximum_bytes: self.maximum_bytes,
        }
    }
}

#[tokio::test]
async fn what_the_extension_said_before_the_daemon_came_reaches_it_in_order() {
    let mut waiting = WaitingRelay::start(standard_settings()).await;
    let hello = provider_hello("browser-bridge");
    waiting.extension_sends(&hello).await;
    waiting.extension_sends(&snapshot(&[tab_thing()])).await;
    waiting.has_read_all_that_was_sent().await;
    let mut under_test = waiting.met();
    assert_eq!(under_test.daemon_receives().await, Some(hello));
    assert_eq!(
        under_test.daemon_receives().await,
        Some(snapshot(&[tab_thing()]))
    );
    under_test.daemon_sends(&welcome()).await;
    assert_eq!(under_test.extension_receives().await, Some(welcome()));
}

/// The daemon comes while a message has only partly arrived.
#[tokio::test]
async fn a_hello_cut_by_the_daemons_coming_is_whole_when_it_reaches_it() {
    let mut waiting = WaitingRelay::start(standard_settings()).await;
    let hello = provider_hello("browser-bridge");
    let payload = serde_json::to_vec(&hello).expect("JSON");
    let mut frame = Vec::new();
    write_frame(&mut frame, &payload, usize::MAX)
        .await
        .expect("framed");
    let (first, rest) = frame.split_at(frame.len() / 2);
    waiting.extension.write_all(first).await.expect("read");
    waiting.has_read_all_that_was_sent().await;
    let mut under_test = waiting.met();
    under_test.extension.write_all(rest).await.expect("read");
    assert_eq!(under_test.daemon_receives().await, Some(hello));
}

#[tokio::test]
async fn settings_changed_before_the_daemon_comes_reach_the_extension() {
    let mut waiting = WaitingRelay::start(standard_settings()).await;
    let changed = waiting.settings_change().await;
    assert_eq!(changed["configuration_problem"], json!("a reason"));
}

#[tokio::test]
async fn the_browser_closing_the_port_ends_the_wait_for_the_daemon() {
    for says_hello in [false, true] {
        let mut waiting = WaitingRelay::start(standard_settings()).await;
        if says_hello {
            waiting
                .extension_sends(&provider_hello("browser-bridge"))
                .await;
        }
        waiting.extension.shutdown().await.expect("closed");
        let relay_end = waiting.ended().await;
        assert_eq!(relay_end, RelayEnd::ExtensionClosedBeforeDaemon);
        assert!(relay_end.is_orderly());
    }
}

#[tokio::test]
async fn a_goodbye_ends_the_wait_for_the_daemon() {
    let mut waiting = WaitingRelay::start(standard_settings()).await;
    waiting
        .extension_sends(&provider_hello("browser-bridge"))
        .await;
    waiting
        .extension_sends(&json!({"jsonrpc": "2.0", "method": "goodbye", "params": {}}))
        .await;
    assert_eq!(waiting.ended().await, RelayEnd::ExtensionSaidGoodbye);
}

#[tokio::test]
async fn what_the_relay_refuses_it_refuses_before_the_daemon_comes_too() {
    let mut waiting = WaitingRelay::start(standard_settings()).await;
    waiting
        .extension_sends(&provider_hello("macos-windows"))
        .await;
    assert_eq!(
        waiting.ended().await,
        RelayEnd::ExtensionMessageRefused("hello_for_another_provider")
    );
    let mut waiting = WaitingRelay::start(settings_with(None, 1024)).await;
    // Only the length: the body is never waited for.
    let declared = 1025_u32.to_ne_bytes();
    waiting.extension.write_all(&declared).await.expect("read");
    assert_eq!(
        waiting.ended().await,
        RelayEnd::ExtensionFrameRefused("extension_frame_oversized")
    );
}

#[tokio::test]
async fn no_more_than_one_message_of_the_largest_size_is_held_for_the_daemon() {
    let mut waiting = WaitingRelay::start(settings_with(None, 2048)).await;
    waiting
        .extension_sends(&provider_hello("browser-bridge"))
        .await;
    let window = snapshot(&[window_thing(None)]);
    let encoded = |message: &Value| serde_json::to_vec(message).expect("JSON").len() + 1;
    let room = 2048 - encoded(&provider_hello("browser-bridge"));
    for _ in 0..=room / encoded(&window) {
        waiting.extension_sends(&window).await;
    }
    assert_eq!(
        waiting.ended().await,
        RelayEnd::ExtensionMessageRefused("too_much_before_daemon")
    );
}

#[tokio::test]
async fn a_connect_that_waiting_does_not_mend_ends_the_relay_with_its_category() {
    let waiting = WaitingRelay::start(standard_settings()).await;
    let WaitingRelay {
        daemon_comes,
        running,
        extension: _extension,
        ..
    } = waiting;
    let refused = ConnectError::Io(std::io::ErrorKind::PermissionDenied.into());
    assert!(daemon_comes.send(Err(refused)).is_ok());
    let relay_end = within_backstop("the relay to end", running)
        .await
        .expect("the relay did not panic");
    assert_eq!(relay_end, RelayEnd::DaemonUnreachable("connect_failed"));
    assert!(!relay_end.is_orderly());
}

#[tokio::test(start_paused = true)]
async fn the_welcome_deadline_counts_from_when_the_daemon_came() {
    let time = HeldTime::hold();
    let mut waiting = WaitingRelay::start(settings_with_a_deadline_to_reach()).await;
    waiting
        .extension_sends(&provider_hello("browser-bridge"))
        .await;
    time.advance(WELCOME_DEADLINE * 2).await;
    let under_test = waiting.met();
    under_test.ends_at_the_welcome_deadline(&time).await;
}
