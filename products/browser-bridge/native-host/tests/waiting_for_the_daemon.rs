//! The built host and a daemon that is not there yet, over a real socket in
//! a home folder of the test's own (T48): the host gives the extension its
//! settings, waits, and ends when the browser closes the port. Each test
//! plays the browser, on the host's standard input and output, and the
//! daemon, on the socket. The last test runs the host's relay in the test's
//! own process, where it can hold the clock still.
//!
//! The tests run one at a time: they close sockets and pipes and wait for
//! the host to see it, and a process started by another test meanwhile could
//! hold a copy open.
#![cfg(target_os = "macos")]

use std::io::{BufReader, Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::{ChildStdin, Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

use serde_json::{Value, json};
use tfii_browser_native_host::bridge_settings::{BridgeSettings, SettingsChannel};
use tfii_browser_native_host::bridge_values::BridgeValues;
use tfii_browser_native_host::native_messaging::{FrameRead, read_frame, write_frame};
use tfii_browser_native_host::relay::{RelaySettings, SettingsFeed, relay_to_daemon};
use tfii_client::DaemonEndpoint;
use tfii_client::framing::{BoundedLineReader, LineRead};
use tfii_protocol::generated::PROTOCOL_VERSION;
use tfii_provider_contract::fixtures::{ScratchDirectory, listen_at};
use tfii_provider_contract::spawned_child::SpawnedChild;
use tfii_provider_contract::waits::{HeldTime, receive_within_backstop, within_backstop};
use tokio::io::{AsyncWriteExt, ReadHalf, WriteHalf};
use tokio::net::{UnixListener, UnixStream};
use tokio::sync::{Mutex, MutexGuard, watch};

static ONE_AT_A_TIME: Mutex<()> = Mutex::const_new(());

/// A home folder with no daemon and no configuration file.
struct Home {
    scratch: ScratchDirectory,
    _alone: MutexGuard<'static, ()>,
}

impl Home {
    async fn new() -> Self {
        Self {
            _alone: ONE_AT_A_TIME.lock().await,
            scratch: ScratchDirectory::new(),
        }
    }

    fn endpoint(&self) -> DaemonEndpoint {
        DaemonEndpoint::for_home_directory(self.scratch.path()).expect("short enough")
    }

    fn configuration_path(&self) -> PathBuf {
        tfii_configuration::macos_configuration_path(self.scratch.path())
    }

    /// Writes the configuration file in one step, its folder first.
    fn configure(&self, contents: &str) {
        let path = self.configuration_path();
        std::fs::create_dir_all(path.parent().expect("a folder")).expect("made");
        let other = path.with_extension("saving");
        std::fs::write(&other, contents).expect("written");
        std::fs::rename(other, path).expect("renamed");
    }

    fn start_daemon(&self) -> Daemon {
        let endpoint = self.endpoint();
        std::fs::create_dir_all(endpoint.socket_directory()).expect("made");
        let listener = listen_at(endpoint.socket_path());
        listener.set_nonblocking(true).expect("set");
        Daemon(UnixListener::from_std(listener).expect("on the runtime"))
    }
}

/// The host as a browser starts it for this extension.
struct Host {
    child: SpawnedChild,
    port: Option<ChildStdin>,
    messages: mpsc::Receiver<Value>,
    log: mpsc::Receiver<String>,
}

impl Host {
    fn start(home: &Home) -> Self {
        let origin = BridgeValues::built_in().expect("valid").chromium_origin();
        let mut child = SpawnedChild::spawn(
            Command::new(env!("CARGO_BIN_EXE_tfii-browser-native-host"))
                .arg(origin)
                .env("HOME", home.scratch.path())
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped()),
        );
        let mut output = BufReader::new(child.stdout.take().expect("piped"));
        let mut errors = child.stderr.take().expect("piped");
        let (send_message, messages) = mpsc::channel();
        std::thread::spawn(move || {
            let mut length = [0; 4];
            while output.read_exact(&mut length).is_ok() {
                let length = usize::try_from(u32::from_ne_bytes(length)).expect("it fits");
                let mut payload = vec![0; length];
                output.read_exact(&mut payload).expect("a whole message");
                let message = serde_json::from_slice(&payload).expect("JSON");
                if send_message.send(message).is_err() {
                    return;
                }
            }
        });
        let (send_log, log) = mpsc::channel();
        std::thread::spawn(move || {
            let mut written = String::new();
            errors.read_to_string(&mut written).expect("text");
            let _ = send_log.send(written);
        });
        Self {
            port: child.stdin.take(),
            child,
            messages,
            log,
        }
    }

    fn says(&mut self, message: &Value) {
        let payload = message.to_string();
        let length = u32::try_from(payload.len()).expect("small");
        let port = self.port.as_mut().expect("open");
        port.write_all(&length.to_ne_bytes()).expect("it reads");
        port.write_all(payload.as_bytes()).expect("it reads");
    }

    fn hears(&self, awaited: &str) -> Value {
        receive_within_backstop(awaited, &self.messages)
    }

    /// Waits for the settings a changed file gives. The host does all its
    /// work on one thread, so by then it has looked for the daemon and found
    /// none.
    fn hears_changed_settings(&self, home: &Home) {
        assert_eq!(self.hears("the settings")["method"], "bridge.settings");
        home.configure(
            r#"{"format_version": 1, "browser": {"excluded_url_hosts": ["bank.example"]}}"#,
        );
        assert_eq!(
            self.hears("the changed settings")["params"]["excluded_url_hosts"],
            json!(["bank.example"])
        );
    }

    /// Waits for the host to end by itself, and gives whether it reported
    /// success, and its log.
    fn ended(mut self) -> (bool, Vec<Value>) {
        let written = receive_within_backstop("the host to end", &self.log);
        let status = self.child.wait().expect("waited for");
        let log = written
            .lines()
            .map(|line| serde_json::from_str(line).expect("one JSON object"))
            .collect();
        (status.success(), log)
    }
}

/// Each line's event and, where it has one, its category.
fn events(log: &[Value]) -> Vec<(&str, Option<&str>)> {
    log.iter()
        .map(|line| {
            let event = line["event"].as_str().expect("an event");
            (event, line["category"].as_str())
        })
        .collect()
}

const STARTED: (&str, Option<&str>) = ("native_host_started", None);
const CONFIGURED: (&str, Option<&str>) = ("native_host_configuration_applied", None);

struct Daemon(UnixListener);

impl Daemon {
    async fn accept(&self) -> Session {
        let (stream, _) = within_backstop("the host to connect", self.0.accept())
            .await
            .expect("accepted");
        let (reader, writer) = tokio::io::split(stream);
        Session {
            lines: BoundedLineReader::new(reader),
            writer,
        }
    }
}

struct Session {
    lines: BoundedLineReader<ReadHalf<UnixStream>>,
    writer: WriteHalf<UnixStream>,
}

impl Session {
    async fn receives(&mut self, awaited: &str) -> Value {
        let read = within_backstop(awaited, self.lines.read_line())
            .await
            .expect("read");
        let LineRead::Line(line) = read else {
            panic!("no line: {read:?}");
        };
        serde_json::from_slice(&line).expect("JSON")
    }

    async fn sends(&mut self, message: &Value) {
        let line = format!("{message}\n");
        within_backstop("the host to read", self.writer.write_all(line.as_bytes()))
            .await
            .expect("written");
    }
}

fn protocol() -> Value {
    json!({"major": PROTOCOL_VERSION.major.get(), "minor": PROTOCOL_VERSION.minor.get()})
}

fn hello() -> Value {
    json!({"jsonrpc": "2.0", "id": 1, "method": "hello", "params": {
        "role": "provider", "protocol": protocol(), "provider_id": "browser-bridge",
        "display_name": "Browser bridge", "instance_label": "Example",
        "kinds": [
            {"kind": "browser.window", "continuity": "session"},
            {"kind": "browser.tab", "continuity": "session"}
        ],
        "can_focus": true}})
}

/// Has the daemon meet the host, which has said its hello, and the two carry
/// a welcome one way and a status the other.
async fn assert_session_made(daemon: &Daemon, host: &mut Host) -> Session {
    let mut session = daemon.accept().await;
    assert_eq!(session.receives("the hello").await, hello());
    let welcome = json!({"jsonrpc": "2.0", "id": 1, "result": {
        "method": "hello", "protocol": protocol(),
        "session": {"role": "provider", "epoch": 7},
        "operations": ["provider.status"], "filter_fields": ["kind"], "kinds": []}});
    session.sends(&welcome).await;
    assert_eq!(host.hears("the welcome"), welcome);
    let status = json!({"jsonrpc": "2.0", "method": "provider.status",
        "params": {"status": {"state": "healthy"}}});
    host.says(&status);
    assert_eq!(session.receives("the status").await, status);
    session
}

/// No folder of the daemon's is there either, as before the first start.
#[tokio::test]
async fn a_daemon_that_starts_after_the_host_is_met_and_the_wait_is_not_logged() {
    let home = Home::new().await;
    let mut host = Host::start(&home);
    host.says(&hello());
    host.hears_changed_settings(&home);
    let daemon = home.start_daemon();
    let _session = assert_session_made(&daemon, &mut host).await;
    drop(host.port.take());
    let (succeeded, log) = host.ended();
    assert!(succeeded);
    let ended = ("native_host_ended", Some("extension_closed"));
    assert_eq!(events(&log), [STARTED, CONFIGURED, CONFIGURED, ended]);
}

#[tokio::test]
async fn the_browser_closing_the_port_ends_a_host_that_waits() {
    let home = Home::new().await;
    let mut host = Host::start(&home);
    host.says(&hello());
    host.hears_changed_settings(&home);
    drop(host.port.take());
    let (succeeded, log) = host.ended();
    assert!(succeeded);
    let ended = ("native_host_ended", Some("extension_closed_before_daemon"));
    assert_eq!(events(&log), [STARTED, CONFIGURED, CONFIGURED, ended]);
}

/// The daemon goes and leaves its socket's name behind. The host ends, which
/// tells the extension; the next host waits for the next daemon.
#[tokio::test]
async fn a_restarted_daemon_is_met_by_the_next_host() {
    let home = Home::new().await;
    let daemon = home.start_daemon();
    let mut first_host = Host::start(&home);
    first_host.says(&hello());
    first_host.hears("the settings");
    let session = assert_session_made(&daemon, &mut first_host).await;
    drop((session, daemon));
    let (succeeded, log) = first_host.ended();
    assert!(succeeded);
    let ended = ("native_host_ended", Some("daemon_closed"));
    assert_eq!(events(&log), [STARTED, CONFIGURED, ended]);
    assert!(home.endpoint().socket_path().exists());
    let mut next_host = Host::start(&home);
    next_host.says(&hello());
    next_host.hears_changed_settings(&home);
    let daemon = home.start_daemon();
    assert_session_made(&daemon, &mut next_host).await;
}

#[tokio::test]
async fn a_socket_the_user_may_not_reach_is_reported_and_not_waited_for() {
    let home = Home::new().await;
    let _daemon = home.start_daemon();
    let endpoint = home.endpoint();
    let set_mode = |mode| {
        let permissions = std::fs::Permissions::from_mode(mode);
        std::fs::set_permissions(endpoint.socket_directory(), permissions).expect("set");
    };
    set_mode(0);
    let (succeeded, log) = Host::start(&home).ended();
    set_mode(0o700);
    assert!(!succeeded);
    let unreachable = ("native_host_daemon_unreachable", Some("connect_failed"));
    assert_eq!(events(&log), [STARTED, CONFIGURED, unreachable]);
}

/// Tokio's clock stands still from the host's first look until the daemon is
/// met, so no look on a timer, however short, can be what meets it: only the
/// change on the disk can.
#[tokio::test(start_paused = true)]
async fn the_daemon_wakes_the_host_with_the_clock_standing_still() {
    let time = HeldTime::hold();
    let home = Home::new().await;
    let endpoint = home.endpoint();
    std::fs::create_dir_all(endpoint.socket_directory()).expect("made");
    let values = BridgeValues::built_in().expect("valid");
    let maximum_bytes = values.maximum_native_message_bytes;
    let (change_settings, settings) = watch::channel(BridgeSettings::defaults());
    let feed = SettingsFeed {
        channel: SettingsChannel::from_values(&values),
        settings,
    };
    let relay_settings = RelaySettings {
        provider_id: values.provider_id,
        window_kind: values.window_kind,
        tab_kind: values.tab_kind,
        maximum_native_message_bytes: maximum_bytes,
        browser_process_id: None,
        welcome_deadline: Duration::from_millis(values.welcome_deadline_milliseconds),
    };
    let (mut extension, host_end) = tokio::io::duplex(1 << 16);
    let _relaying = tokio::spawn(async move {
        let (input, output) = tokio::io::split(host_end);
        relay_to_daemon(input, output, &endpoint, &relay_settings, feed).await
    });
    let hello_payload = hello().to_string();
    write_frame(&mut extension, hello_payload.as_bytes(), maximum_bytes)
        .await
        .expect("it reads");
    // The host works in one task, so once settings have come a second time it
    // has looked for the daemon and found none.
    let mut next_settings = async |awaited: &str| {
        let read = within_backstop(awaited, read_frame(&mut extension, maximum_bytes)).await;
        assert!(matches!(read, Ok(FrameRead::Message(_))), "{read:?}");
        change_settings.send_modify(|_| {});
    };
    next_settings("the settings").await;
    next_settings("the changed settings").await;
    // Past the least time between two looks that changes bring, and far short
    // of the first pause, so the looks after this need no time to pass. The
    // host then takes a turn, so a timer that was due has been acted on.
    time.advance(Duration::from_millis(100)).await;
    next_settings("the settings changed again").await;
    next_settings("the settings changed once more").await;
    let daemon = home.start_daemon();
    let mut session = daemon.accept().await;
    assert_eq!(session.receives("the hello").await, hello());
}
