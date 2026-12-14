//! The host refuses to start for any other extension id (WE8), checked on
//! the built executable: it exits with a failure, logs why, and never
//! connects to the daemon. A daemon's socket listens where the host would
//! look, so a host that connected despite refusing would be seen; the same
//! socket accepting this extension's host shows the check is not passing
//! for want of anything to connect to.
#![cfg(unix)]

use std::os::unix::net::UnixListener;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use tfii_browser_native_host::bridge_values::BridgeValues;
use tfii_client::DaemonEndpoint;
use tfii_provider_contract::fixtures::ScratchDirectory;
use tfii_provider_contract::spawned_child::SpawnedChild;

const HOST: &str = env!("CARGO_BIN_EXE_tfii-browser-native-host");

/// Far beyond what a local connect takes.
const CONNECT_LIMIT: Duration = Duration::from_secs(5);

/// How long a refusing host is watched for a connection.
const REFUSAL_WATCH: Duration = Duration::from_millis(500);

fn values() -> BridgeValues {
    BridgeValues::built_in().expect("valid")
}

/// A listening socket at the path the host derives from `home`.
fn listen_as_the_daemon(home: &Path) -> UnixListener {
    let endpoint = DaemonEndpoint::for_home_directory(home).expect("short enough");
    std::fs::create_dir_all(endpoint.socket_directory()).expect("made");
    let listener = UnixListener::bind(endpoint.socket_path()).expect("bound");
    listener.set_nonblocking(true).expect("non blocking");
    listener
}

/// The host, held so a failing assertion stops it too.
fn start_host(home: &Path, arguments: &[&str]) -> SpawnedChild {
    SpawnedChild::spawn(
        Command::new(HOST)
            .args(arguments)
            .env("HOME", home)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped()),
    )
}

fn accepted_within(listener: &UnixListener, limit: Duration) -> bool {
    let started = Instant::now();
    while started.elapsed() < limit {
        if listener.accept().is_ok() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    false
}

fn assert_refused_without_connecting(arguments: &[&str]) {
    let scratch = ScratchDirectory::new();
    let listener = listen_as_the_daemon(scratch.path());
    let host = start_host(scratch.path(), arguments);
    let finished = host.wait_with_output().expect("the host ends by itself");
    assert!(!finished.status.success(), "{arguments:?}");
    let log = String::from_utf8_lossy(&finished.stderr);
    assert!(
        log.contains("\"event\":\"native_host_start_refused\""),
        "{log}"
    );
    assert_eq!(finished.stdout, Vec::<u8>::new());
    assert!(!accepted_within(&listener, REFUSAL_WATCH), "{arguments:?}");
}

#[test]
fn another_chromium_extension_is_refused_without_reaching_the_daemon() {
    let other = format!("chrome-extension://{}/", "b".repeat(32));
    assert_refused_without_connecting(&[&other]);
}

#[test]
fn another_firefox_add_on_is_refused_without_reaching_the_daemon() {
    let manifest = format!("/somewhere/{}.json", values().native_host_name);
    assert_refused_without_connecting(&[&manifest, "someone-else@example.org"]);
}

#[test]
fn this_add_on_id_after_something_other_than_a_manifest_path_is_refused_without_reaching_the_daemon()
 {
    let firefox_id = values().firefox_extension_id;
    assert_refused_without_connecting(&["not-a-path", &firefox_id]);
    assert_refused_without_connecting(&["", &firefox_id]);
}

#[test]
fn no_arguments_are_refused_without_reaching_the_daemon() {
    assert_refused_without_connecting(&[]);
}

#[test]
fn this_extensions_host_does_reach_the_daemon() {
    let scratch = ScratchDirectory::new();
    let listener = listen_as_the_daemon(scratch.path());
    let origin = values().chromium_origin();
    let mut host = start_host(scratch.path(), &[&origin]);
    let connected = accepted_within(&listener, CONNECT_LIMIT);
    // This test started the host, so it stops it.
    let _ = host.kill();
    let _ = host.wait();
    assert!(connected);
}
