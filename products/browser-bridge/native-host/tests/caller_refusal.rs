//! The host refuses to start for any other extension id (WE8), checked on
//! the built executable: it exits with a failure, logs why, and never
//! connects to the daemon. A daemon's socket listens where the host would
//! look, so a host that connected despite refusing would be seen; the same
//! socket accepting this extension's host shows the check is not passing
//! for want of anything to connect to.
#![cfg(unix)]

use std::io::{Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;

use tfii_browser_native_host::bridge_values::BridgeValues;
use tfii_client::DaemonEndpoint;
use tfii_provider_contract::fixtures::ScratchDirectory;
use tfii_provider_contract::spawned_child::{SpawnedChild, output_within_backstop};
use tfii_provider_contract::waits::receive_within_backstop;

const HOST: &str = env!("CARGO_BIN_EXE_tfii-browser-native-host");

/// What the test's own connection says, which no host does.
const TEST_IS_HERE: &[u8] = b"test";

fn values() -> BridgeValues {
    BridgeValues::built_in().expect("valid")
}

/// A listening socket at the path the host derives from `home`.
fn listen_as_the_daemon(home: &Path) -> (UnixListener, PathBuf) {
    let endpoint = DaemonEndpoint::for_home_directory(home).expect("short enough");
    std::fs::create_dir_all(endpoint.socket_directory()).expect("made");
    let listener = UnixListener::bind(endpoint.socket_path()).expect("bound");
    (listener, endpoint.socket_path().to_owned())
}

/// The next to connect, waited for on a thread of its own.
fn next_connection(awaited: &str, listener: UnixListener) -> UnixStream {
    let (connected, connection) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = connected.send(listener.accept());
    });
    let (stream, _) = receive_within_backstop(awaited, &connection).expect("accepted");
    stream
}

/// The host has ended when the test itself connects, so were there a
/// connection of the host's it would be the first in the queue.
fn assert_refused_without_connecting(arguments: &[&str]) {
    let scratch = ScratchDirectory::new();
    let (listener, socket_path) = listen_as_the_daemon(scratch.path());
    let finished = output_within_backstop(
        "the host to end by itself",
        Command::new(HOST)
            .args(arguments)
            .env("HOME", scratch.path()),
    );
    assert!(!finished.status.success(), "{arguments:?}");
    let log = String::from_utf8_lossy(&finished.stderr);
    assert!(
        log.contains("\"event\":\"native_host_start_refused\""),
        "{log}"
    );
    assert_eq!(finished.stdout, Vec::<u8>::new());
    let mut own = UnixStream::connect(socket_path).expect("the queue has room");
    own.write_all(TEST_IS_HERE).expect("written");
    drop(own);
    let mut said = Vec::new();
    next_connection("the test's own connection", listener)
        .read_to_end(&mut said)
        .expect("read");
    assert_eq!(said, TEST_IS_HERE, "the host connected: {arguments:?}");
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
    let (listener, _) = listen_as_the_daemon(scratch.path());
    // Held, so it is stopped however the test ends.
    let _host = SpawnedChild::spawn(
        Command::new(HOST)
            .arg(values().chromium_origin())
            .env("HOME", scratch.path())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped()),
    );
    next_connection("the host to connect", listener);
}
