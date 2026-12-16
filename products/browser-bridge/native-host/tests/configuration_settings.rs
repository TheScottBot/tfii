//! The configuration file reaching the extension (section 15, T28): read
//! at the host's start, read again when it changes, a refused change
//! keeping the last good settings with its reason logged once, the log
//! never naming a rule, and the settings sent to the extension first and
//! again on each change. Every file is in a temporary folder of the test's
//! own.

use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{Value, json};
use tfii_browser_native_host::bridge_settings::{BridgeSettings, SettingsChannel};
use tfii_browser_native_host::bridge_values::BridgeValues;
use tfii_browser_native_host::configuration_watch::{ConfigurationWatch, keep_watching};
use tfii_browser_native_host::native_messaging::{FrameRead, read_frame, write_frame};
use tfii_browser_native_host::relay::{RelayEnd, RelaySettings, SettingsFeed, relay_with_settings};
use tfii_configuration::BrowserConfiguration;
use tokio::sync::watch;

const STEP_LIMIT: Duration = Duration::from_secs(5);
const SECRET_RULE: &str = "my-own-bank.example";

struct TemporaryFolder(PathBuf);

impl TemporaryFolder {
    fn new() -> Self {
        static COUNT: AtomicUsize = AtomicUsize::new(0);
        let folder = std::env::temp_dir().join(format!(
            "tfii-native-host-configuration-{}-{}",
            std::process::id(),
            COUNT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&folder).expect("a temporary folder");
        Self(folder)
    }

    fn path(&self) -> PathBuf {
        self.0.join("configuration.json")
    }

    fn write(&self, contents: &str) {
        std::fs::write(self.path(), contents).expect("written");
    }
}

impl Drop for TemporaryFolder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn file_with(private_windows: bool, rules: &[&str]) -> String {
    json!({
        "format_version": 1,
        "browser": {"index_private_windows": private_windows, "excluded_url_hosts": rules},
    })
    .to_string()
}

fn browser(private_windows: bool, rules: &[&str]) -> BrowserConfiguration {
    BrowserConfiguration {
        index_private_windows: private_windows,
        excluded_url_hosts: rules.iter().map(|rule| (*rule).to_owned()).collect(),
    }
}

/// A file of these contents, already looked at once.
fn looked_at(contents: &str) -> (TemporaryFolder, ConfigurationWatch) {
    let folder = TemporaryFolder::new();
    folder.write(contents);
    let mut configuration = ConfigurationWatch::new(folder.path());
    configuration.look();
    (folder, configuration)
}

fn logged(line: &str) -> Value {
    assert!(!line.contains('\n'), "{line}");
    serde_json::from_str(line).expect("one JSON object")
}

#[test]
fn the_file_is_read_at_the_first_look() {
    let folder = TemporaryFolder::new();
    folder.write(&file_with(true, &["bank.example"]));
    let mut configuration = ConfigurationWatch::new(folder.path());
    let line = configuration.look().expect("the first look reads the file");
    assert_eq!(logged(&line)["event"], "native_host_configuration_applied");
    assert_eq!(logged(&line)["excluded_url_hosts"], 1);
    assert_eq!(
        configuration.settings(),
        &BridgeSettings {
            browser: Some(browser(true, &["bank.example"])),
            configuration_problem: None,
        }
    );
}

#[test]
fn a_missing_file_gives_the_defaults_and_is_no_problem() {
    let folder = TemporaryFolder::new();
    let mut configuration = ConfigurationWatch::new(folder.path());
    let line = configuration.look().expect("the first look always logs");
    assert_eq!(logged(&line)["event"], "native_host_configuration_applied");
    assert_eq!(configuration.settings(), &BridgeSettings::defaults());
    assert_eq!(configuration.look(), None);
}

#[test]
fn a_change_is_read_at_the_next_look_and_an_unchanged_file_is_not() {
    let (folder, mut configuration) = looked_at(&file_with(false, &["bank.example"]));
    assert_eq!(configuration.look(), None);
    folder.write(&file_with(true, &["bank.example", "health.example"]));
    assert!(configuration.look().is_some());
    assert_eq!(
        configuration.settings().browser,
        Some(browser(true, &["bank.example", "health.example"]))
    );
    assert_eq!(configuration.look(), None);
}

#[test]
fn an_edit_keeping_the_length_and_the_modification_time_is_read() {
    let (folder, mut configuration) = looked_at(&file_with(false, &["bank1.example"]));
    let modified = std::fs::metadata(folder.path())
        .and_then(|metadata| metadata.modified())
        .expect("a modification time");
    folder.write(&file_with(false, &["bank2.example"]));
    std::fs::File::options()
        .write(true)
        .open(folder.path())
        .and_then(|file| file.set_modified(modified))
        .expect("the time set back");
    assert!(configuration.look().is_some());
    assert_eq!(
        configuration.settings().browser,
        Some(browser(false, &["bank2.example"]))
    );
}

#[test]
fn a_file_gone_at_one_look_is_kept_until_the_next_look_finds_it_gone_too() {
    let good = BridgeSettings {
        browser: Some(browser(false, &["bank.example"])),
        configuration_problem: None,
    };
    let (folder, mut configuration) = looked_at(&file_with(false, &["bank.example"]));
    // An editor saving by rename leaves a moment with no file.
    std::fs::remove_file(folder.path()).expect("removed");
    assert_eq!(configuration.look(), None);
    assert_eq!(configuration.settings(), &good);
    folder.write(&file_with(false, &["bank.example"]));
    assert_eq!(configuration.look(), None);
    assert_eq!(configuration.settings(), &good);
    std::fs::remove_file(folder.path()).expect("removed");
    assert_eq!(configuration.look(), None);
    assert!(configuration.look().is_some());
    assert_eq!(configuration.settings(), &BridgeSettings::defaults());
    assert!(!folder.0.join("configuration.last-good.json").exists());
}

#[cfg(unix)]
#[test]
fn a_link_to_nothing_counts_as_a_missing_file() {
    let (folder, mut configuration) = looked_at(&file_with(false, &["bank.example"]));
    std::fs::remove_file(folder.path()).expect("removed");
    std::os::unix::fs::symlink(folder.0.join("moved-away.json"), folder.path()).expect("a link");
    assert_eq!(configuration.look(), None);
    assert!(configuration.look().is_some());
    assert_eq!(configuration.settings(), &BridgeSettings::defaults());
}

#[test]
fn the_last_good_file_outlives_the_host_that_read_it() {
    let (folder, _first_host) = looked_at(&file_with(false, &["bank.example"]));
    let copy = folder.0.join("configuration.last-good.json");
    assert_eq!(
        std::fs::read_to_string(&copy).expect("the copy is written"),
        file_with(false, &["bank.example"])
    );
    folder.write("{\"format_version\": 1, \"browser\": ");
    let mut next_host = ConfigurationWatch::new(folder.path());
    let line = next_host.look().expect("read");
    assert_eq!(logged(&line)["event"], "native_host_configuration_refused");
    assert_eq!(logged(&line)["last_good"], "applied");
    assert_eq!(
        next_host.settings().browser,
        Some(browser(false, &["bank.example"]))
    );
    assert!(next_host.settings().configuration_problem.is_some());
    // The copy is kept until a good file replaces it or the file goes.
    assert!(copy.exists());
}

#[test]
fn a_last_good_copy_that_is_itself_refused_gives_no_settings() {
    let folder = TemporaryFolder::new();
    std::fs::write(folder.0.join("configuration.last-good.json"), "not JSON").expect("written");
    folder.write("{}");
    let mut configuration = ConfigurationWatch::new(folder.path());
    let line = configuration.look().expect("read");
    assert_eq!(logged(&line)["last_good"], "none");
    assert_eq!(configuration.settings().browser, None);
}

#[test]
fn a_refused_change_keeps_the_last_good_settings_and_is_logged_once() {
    let (folder, mut configuration) = looked_at(&file_with(false, &["bank.example"]));
    folder.write(&file_with(
        true,
        &["ok.example", &format!("{SECRET_RULE}/")],
    ));
    let line = configuration.look().expect("the change is read");
    assert_eq!(
        logged(&line),
        json!({
            "event": "native_host_configuration_refused",
            "category": "host_rule_forbidden_character",
            "field": "browser.excluded_url_hosts",
            "position": 2,
            "last_good": "kept",
        })
    );
    assert_eq!(
        configuration.settings().browser,
        Some(browser(false, &["bank.example"]))
    );
    let problem = configuration
        .settings()
        .configuration_problem
        .clone()
        .expect("the reason is kept to be shown");
    assert!(problem.contains("rule 2"), "{problem}");
    assert!(!problem.contains("bank"), "{problem}");
    // Logged once for the change, however often the file is looked at.
    assert_eq!(configuration.look(), None);
    assert_eq!(configuration.look(), None);
    folder.write(&file_with(true, &["health.example"]));
    assert!(configuration.look().is_some());
    assert_eq!(
        configuration.settings(),
        &BridgeSettings {
            browser: Some(browser(true, &["health.example"])),
            configuration_problem: None,
        }
    );
}

#[test]
fn a_file_refused_at_the_start_with_no_last_good_copy_gives_no_settings() {
    let folder = TemporaryFolder::new();
    folder.write(r#"{"format_version": 1, "browser": {"excluded_url_hosts": [""]}}"#);
    let mut configuration = ConfigurationWatch::new(folder.path());
    let line = configuration.look().expect("read");
    assert_eq!(logged(&line)["category"], "host_rule_empty");
    assert_eq!(configuration.settings().browser, None);
    assert!(configuration.settings().configuration_problem.is_some());
    // The message then carries the reason and no settings, so the
    // extension keeps what it has.
    let message: Value =
        serde_json::from_slice(&configuration.settings().message(&channel())).expect("JSON");
    let params = message["params"].as_object().expect("params");
    assert!(params.contains_key("configuration_problem"));
    assert!(!params.contains_key("excluded_url_hosts"));
    assert!(!params.contains_key("index_private_windows"));
}

#[test]
fn the_log_never_names_a_rule() {
    let folder = TemporaryFolder::new();
    folder.write(&file_with(true, &[SECRET_RULE]));
    let mut configuration = ConfigurationWatch::new(folder.path());
    let mut lines = vec![configuration.look().expect("read")];
    for refused in [
        file_with(true, &[SECRET_RULE, &format!("{SECRET_RULE}:443")]),
        format!(r#"{{"format_version": 1, "{SECRET_RULE}": true}}"#),
        format!(r#"{{"format_version": 1, "browser": {{"{SECRET_RULE}": [1]}}}}"#),
        format!(r#"{{"format_version": 1, "browser": {{"excluded_url_hosts": ["{SECRET_RULE}" "#),
    ] {
        folder.write(&refused);
        lines.push(configuration.look().expect("each change is read"));
    }
    for line in &lines {
        assert!(!line.contains("bank"), "{line}");
    }
}

fn channel() -> SettingsChannel {
    SettingsChannel::from_values(&BridgeValues::built_in().expect("the built in values"))
}

async fn next_frame(extension: &mut tokio::io::DuplexStream) -> Value {
    let frame = tokio::time::timeout(STEP_LIMIT, read_frame(extension, 1 << 20))
        .await
        .expect("a frame in time")
        .expect("a duplex stream does not fail");
    match frame {
        FrameRead::Message(payload) => serde_json::from_slice(&payload).expect("JSON"),
        other => panic!("not a message: {other:?}"),
    }
}

fn settings_message(private_windows: bool, rules: &[&str], problem: Option<&str>) -> Value {
    let mut message = json!({
        "jsonrpc": "2.0",
        "method": "bridge.settings",
        "params": {
            "version": {"major": 1, "minor": 0},
            "index_private_windows": private_windows,
            "excluded_url_hosts": rules,
        },
    });
    if let Some(problem) = problem {
        message["params"]["configuration_problem"] = json!(problem);
    }
    message
}

fn relay_settings() -> RelaySettings {
    RelaySettings {
        provider_id: "browser-bridge".to_owned(),
        window_kind: "browser.window".to_owned(),
        tab_kind: "browser.tab".to_owned(),
        maximum_native_message_bytes: 1 << 20,
        browser_process_id: None,
        welcome_deadline: STEP_LIMIT * 2,
    }
}

fn protocol_version() -> Value {
    let version = tfii_protocol::generated::PROTOCOL_VERSION;
    json!({"major": version.major.get(), "minor": version.minor.get()})
}

/// The relay, with settings, between the two ends given.
fn relaying_with(
    host_extension_end: tokio::io::DuplexStream,
    host_daemon_end: tokio::io::DuplexStream,
    settings: watch::Receiver<BridgeSettings>,
) -> tokio::task::JoinHandle<RelayEnd> {
    let feed = SettingsFeed {
        channel: channel(),
        settings,
    };
    tokio::spawn(async move {
        let (input, output) = tokio::io::split(host_extension_end);
        relay_with_settings(input, output, host_daemon_end, &relay_settings(), feed).await
    })
}

#[tokio::test]
async fn the_settings_go_before_anything_the_daemon_has_already_sent() {
    // Whichever way the relay's directions are polled, the settings are
    // written first; tried many times, since an unordered poll may win by
    // chance.
    for _ in 0..32 {
        let (mut extension, host_extension_end) = tokio::io::duplex(1 << 16);
        let (mut daemon, host_daemon_end) = tokio::io::duplex(1 << 16);
        let welcome = json!({"jsonrpc": "2.0", "id": 1, "result": {"method": "hello",
            "protocol": protocol_version(), "session": {"role": "provider", "epoch": 7},
            "operations": ["provider.snapshot"], "filter_fields": ["kind"], "kinds": []}});
        let mut line = welcome.to_string().into_bytes();
        line.push(b'\n');
        tokio::io::AsyncWriteExt::write_all(&mut daemon, &line)
            .await
            .expect("written");
        let (_sender, receiver) = watch::channel(BridgeSettings::defaults());
        let relaying = relaying_with(host_extension_end, host_daemon_end, receiver);
        assert_eq!(
            next_frame(&mut extension).await["method"],
            "bridge.settings"
        );
        assert_eq!(next_frame(&mut extension).await, welcome);
        relaying.abort();
    }
}

#[tokio::test]
async fn the_extension_gets_the_settings_first_and_again_on_each_change() {
    let (mut extension, host_extension_end) = tokio::io::duplex(1 << 16);
    let (daemon, host_daemon_end) = tokio::io::duplex(1 << 16);
    let (sender, receiver) = watch::channel(BridgeSettings {
        browser: Some(browser(false, &["bank.example"])),
        configuration_problem: None,
    });
    let relaying = relaying_with(host_extension_end, host_daemon_end, receiver);
    assert_eq!(
        next_frame(&mut extension).await,
        settings_message(false, &["bank.example"], None)
    );
    sender.send_replace(BridgeSettings {
        browser: Some(browser(true, &["bank.example"])),
        configuration_problem: Some("browser.excluded_url_hosts: rule 2 is empty".to_owned()),
    });
    assert_eq!(
        next_frame(&mut extension).await,
        settings_message(
            true,
            &["bank.example"],
            Some("browser.excluded_url_hosts: rule 2 is empty")
        )
    );
    // The provider session still passes through beside the settings.
    let protocol = protocol_version();
    let hello = json!({"jsonrpc": "2.0", "id": 1, "method": "hello", "params": {
        "role": "provider", "protocol": protocol,
        "provider_id": "browser-bridge", "display_name": "Browser bridge", "instance_label": "Firefox",
        "kinds": [
            {"kind": "browser.window", "continuity": "session"},
            {"kind": "browser.tab", "continuity": "session"},
        ],
        "can_focus": true}});
    write_frame(&mut extension, hello.to_string().as_bytes(), usize::MAX)
        .await
        .expect("written");
    let mut daemon_lines = tfii_client::framing::BoundedLineReader::new(daemon);
    let line = tokio::time::timeout(STEP_LIMIT, daemon_lines.read_line())
        .await
        .expect("in time")
        .expect("read");
    assert!(matches!(line, tfii_client::framing::LineRead::Line(_)));
    relaying.abort();
}

#[tokio::test]
async fn keep_watching_sends_a_change_and_logs_it() {
    let (folder, configuration) = looked_at(&file_with(false, &[]));
    let (sender, mut receiver) = watch::channel(configuration.settings().clone());
    let lines = Arc::new(Mutex::new(Vec::<String>::new()));
    let recorded = Arc::clone(&lines);
    let watching = tokio::spawn(keep_watching(
        configuration,
        sender,
        Duration::from_millis(20),
        move |line| recorded.lock().expect("unpoisoned").push(line.to_owned()),
    ));
    folder.write(&file_with(true, &["bank.example", "health.example"]));
    tokio::time::timeout(STEP_LIMIT, receiver.changed())
        .await
        .expect("the change is sent in time")
        .expect("the watch runs");
    assert_eq!(
        receiver.borrow().browser,
        Some(browser(true, &["bank.example", "health.example"]))
    );
    folder.write(&file_with(true, &["bank.example", ""]));
    tokio::time::timeout(STEP_LIMIT, receiver.changed())
        .await
        .expect("the refusal is sent in time")
        .expect("the watch runs");
    assert!(receiver.borrow().configuration_problem.is_some());
    // Several more looks pass with the file unchanged.
    tokio::time::sleep(Duration::from_millis(100)).await;
    let lines = lines.lock().expect("unpoisoned").clone();
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert_eq!(
        logged(&lines[1])["event"],
        "native_host_configuration_refused"
    );
    drop(receiver);
    tokio::time::timeout(STEP_LIMIT, watching)
        .await
        .expect("the watch ends once nothing receives")
        .expect("no panic");
}
