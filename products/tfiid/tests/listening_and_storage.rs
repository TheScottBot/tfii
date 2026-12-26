//! WE10's two guarantees about the installed daemon, checked on the real
//! executable as its `LaunchAgent` starts it, with only `HOME` and `TMPDIR`
//! pointed at a scratch folder: it opens no network listener (section 19,
//! WR3), and nothing under the user's folders gains Thing data after a
//! session (section 22: held in memory only, never written to disk).
#![cfg(target_os = "macos")]

use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;

use tfii_client::{ConsumerClient, DaemonEndpoint};
use tfii_protocol::generated::{ClientName, FeedChange, Query, SearchLimit};
use tfii_provider_contract::fixtures::{ScratchDirectory, provided_thing, provider_hello};
use tfii_provider_contract::provider_double::{ProviderDouble, ProviderDoubleScript};
use tfii_provider_contract::spawned_child::{SpawnedChild, left_running_after_a_panic};
use tfii_provider_contract::waits::{receive_within_backstop, within_backstop};
use tfiid::BROWSER_BRIDGE_PROVIDER_ID;

/// Text no file or log line may hold once the session is over. Each is
/// distinctive, so finding one cannot be a coincidence.
const PLANTED_TITLE: &str = "planted-title-q7x2-for-storage-check";
const PLANTED_QUERY: &str = "planted-query-k9w4";

/// The daemon as its `LaunchAgent` runs it: no arguments, its own scratch
/// home, and its standard error kept for the log checks. Held in a
/// `SpawnedChild`, so a failing assertion stops it too.
struct RunningDaemon {
    daemon: SpawnedChild,
    /// Given everything the daemon wrote to standard error once it ends.
    log: mpsc::Receiver<String>,
    endpoint: DaemonEndpoint,
}

impl RunningDaemon {
    fn start(home: &Path) -> Self {
        let temporary_folder = home.join("tmp");
        std::fs::create_dir_all(&temporary_folder).expect("a temporary folder");
        let mut daemon = SpawnedChild::spawn(
            Command::new(env!("CARGO_BIN_EXE_tfiid"))
                .env("HOME", home)
                .env("TMPDIR", &temporary_folder)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::piped()),
        );
        let endpoint = DaemonEndpoint::for_home_directory(home).expect("a short socket path");
        let mut written = BufReader::new(daemon.stderr.take().expect("piped"));
        let (first_line, started) = mpsc::channel();
        let (whole_log, log_when_ended) = mpsc::channel();
        std::thread::spawn(move || {
            let mut log = String::new();
            written.read_line(&mut log).expect("readable");
            let _ = first_line.send(log.clone());
            written.read_to_string(&mut log).expect("readable");
            let _ = whole_log.send(log);
        });
        // The daemon says it has started once its socket is listening.
        let started = receive_within_backstop("the daemon's first line", &started);
        assert!(started.contains("daemon_started"), "it wrote: {started}");
        Self {
            daemon,
            log: log_when_ended,
            endpoint,
        }
    }

    fn identifier(&self) -> u32 {
        self.daemon.id()
    }

    /// Stops the daemon as launchd does, with SIGTERM, waits until it has
    /// ended, and returns everything it wrote to standard error. Whatever it
    /// does as it ends is then on disk for the checks to see.
    fn stop(mut self) -> String {
        let signalled = Command::new("kill")
            .args(["-TERM", &self.daemon.id().to_string()])
            .status()
            .expect("kill runs");
        assert!(signalled.success(), "the daemon could not be signalled");
        let log = receive_within_backstop("the daemon to end", &self.log);
        self.daemon.wait().expect("the daemon ends");
        log
    }
}

/// The Internet sockets a process has open, as `lsof` lists them; empty
/// when it has none. `lsof` exits with 1 when it finds nothing to list.
fn internet_sockets_of(process_identifier: u32) -> String {
    let listing = Command::new("lsof")
        .args(["-n", "-P", "-a", "-i", "-p"])
        .arg(process_identifier.to_string())
        .output()
        .expect("lsof runs");
    String::from_utf8_lossy(&listing.stdout).into_owned()
}

fn unix_sockets_of(process_identifier: u32) -> String {
    let listing = Command::new("lsof")
        .args(["-n", "-a", "-U", "-p"])
        .arg(process_identifier.to_string())
        .output()
        .expect("lsof runs");
    String::from_utf8_lossy(&listing.stdout).into_owned()
}

fn files_under(folder: &Path, found: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(folder).expect("readable") {
        let path = entry.expect("an entry").path();
        let file_type = std::fs::symlink_metadata(&path)
            .expect("its metadata")
            .file_type();
        if file_type.is_dir() {
            files_under(&path, found);
        } else {
            found.push(path);
        }
    }
}

/// Every path under the folder whose name or bytes hold any of the texts.
fn paths_holding(folder: &Path, texts: &[&str]) -> Vec<PathBuf> {
    let mut files = Vec::new();
    files_under(folder, &mut files);
    files
        .into_iter()
        .filter(|path| {
            let name = path.to_string_lossy().into_owned();
            // A socket cannot be read as a file; its name is still checked.
            let contents = std::fs::read(path).unwrap_or_default();
            texts.iter().any(|text| {
                name.contains(text)
                    || contents
                        .windows(text.len())
                        .any(|window| window == text.as_bytes())
            })
        })
        .collect()
}

/// A failing assertion while the daemon runs must not leave it running:
/// daemons started here and stopped only on success were found hours later
/// with launchd as their parent (T21).
#[test]
fn a_daemon_running_when_its_test_panics_is_stopped() {
    let scratch = ScratchDirectory::new();
    let left_running = left_running_after_a_panic(|identifier| {
        let daemon = RunningDaemon::start(scratch.path());
        *identifier = Some(daemon.identifier());
        panic!("an assertion fails while the daemon runs");
    });
    assert!(!left_running, "the daemon outlived the panic");
}

#[test]
fn the_installed_daemon_opens_no_network_listener() {
    let scratch = ScratchDirectory::new();
    let daemon = RunningDaemon::start(scratch.path());
    let internet_sockets = internet_sockets_of(daemon.identifier());
    // lsof can see this process, or an empty answer would prove nothing.
    let unix_sockets = unix_sockets_of(daemon.identifier());
    let _ = daemon.stop();
    assert_eq!(
        internet_sockets, "",
        "the daemon has an Internet socket open"
    );
    assert!(
        unix_sockets.contains("tfiid"),
        "lsof did not list the daemon's own socket, so it cannot see the daemon"
    );
}

#[test]
fn the_listener_check_sees_a_planted_network_listener() {
    let planted = std::net::TcpListener::bind("127.0.0.1:0").expect("a loopback listener");
    let listed = internet_sockets_of(std::process::id());
    drop(planted);
    assert!(
        listed.contains("LISTEN"),
        "the check missed a listener: {listed}"
    );
}

#[test]
fn nothing_under_the_users_folders_gains_thing_data_after_a_session() {
    let scratch = ScratchDirectory::new();
    let daemon = RunningDaemon::start(scratch.path());
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("a runtime");
    runtime.block_on(async {
        let provider = ProviderDouble::start(
            &daemon.endpoint,
            ProviderDoubleScript::new(
                provider_hello(BROWSER_BRIDGE_PROVIDER_ID, "Firefox"),
                vec![provided_thing("tab-1", PLANTED_TITLE)],
            ),
        )
        .await
        .expect("the browser bridge is enabled");
        let mut consumer = ConsumerClient::connect(
            &daemon.endpoint,
            ClientName::try_from("storage-check").expect("short"),
        )
        .await
        .expect("a consumer");
        consumer.subscribe().await.expect("subscribed");
        within_backstop("the planted Thing", async {
            loop {
                let event = consumer.next_event().await.expect("subscribed");
                let things = match event.change {
                    FeedChange::Snapshot { things, .. } => things.to_vec(),
                    FeedChange::Added { thing } => vec![thing],
                    _ => Vec::new(),
                };
                if things
                    .iter()
                    .any(|thing| thing.details.title.as_str() == PLANTED_TITLE)
                {
                    return;
                }
            }
        })
        .await;
        let _ = consumer
            .search(
                Query::try_from(PLANTED_QUERY).expect("a valid query"),
                SearchLimit::new_const(10),
            )
            .await
            .expect("searched");
        provider.goodbye().await;
    });
    // A session's work is done, and still no Internet socket is open.
    let internet_sockets_after = internet_sockets_of(daemon.identifier());
    assert_eq!(
        internet_sockets_after, "",
        "the daemon has an Internet socket open after a session"
    );
    let log = daemon.stop();
    let holding = paths_holding(scratch.path(), &[PLANTED_TITLE, PLANTED_QUERY]);
    assert!(holding.is_empty(), "Thing data was written to {holding:?}");
    assert!(!log.contains(PLANTED_TITLE), "the log holds a title");
    assert!(!log.contains(PLANTED_QUERY), "the log holds a query");
    // Only the socket and its lock remain, as TRANSPORT.md says.
    let mut files = Vec::new();
    files_under(scratch.path(), &mut files);
    let mut names: Vec<String> = files
        .iter()
        .map(|path| {
            path.strip_prefix(scratch.path())
                .expect("under the scratch folder")
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    names.sort();
    assert_eq!(
        names,
        [
            "Library/Application Support/tfii/socket/tfiid.lock",
            "Library/Application Support/tfii/socket/tfiid.sock",
        ]
    );
}

#[test]
fn the_storage_check_finds_a_planted_title() {
    let scratch = ScratchDirectory::new();
    let planted = scratch.path().join("Library/Caches/planted.json");
    std::fs::create_dir_all(planted.parent().expect("a parent")).expect("a folder");
    std::fs::write(&planted, format!("{{\"title\":\"{PLANTED_TITLE}\"}}")).expect("written");
    assert_eq!(paths_holding(scratch.path(), &[PLANTED_TITLE]), [planted]);
}
