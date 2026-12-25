//! The daemon's socket takes its name only once it accepts connections
//! (TRANSPORT.md, section 1): a client that finds the name of a daemon that
//! is starting is never refused, a stale socket is replaced in one step, and
//! nothing but the user's own socket is ever replaced or removed.
#![cfg(unix)]

use std::io::ErrorKind;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Barrier};

use tfii_client::DaemonEndpoint;
use tfii_provider_contract::fixtures::ScratchDirectory;
use tfiid_ipc::peer::{PeerUser, current_user};
use tfiid_ipc::transport::{BindError, ConnectionListener, UnixSocketListener};

/// Daemon starts watched in each case.
const STARTS: usize = 200;

/// Clients connecting in a tight loop during each start.
const CLIENTS: usize = 3;

/// Far more looks than a start takes, so a socket that never comes fails
/// the test rather than holding it for ever.
const MOST_LOOKS: usize = 5_000_000;

fn own_user() -> PeerUser {
    current_user().expect("own user")
}

/// An endpoint in `scratch` whose directory exists, 0700.
fn endpoint_in(scratch: &ScratchDirectory) -> DaemonEndpoint {
    let endpoint = DaemonEndpoint::for_home_directory(scratch.path()).expect("short");
    std::fs::create_dir_all(endpoint.socket_directory()).expect("made");
    std::fs::set_permissions(
        endpoint.socket_directory(),
        std::fs::Permissions::from_mode(0o700),
    )
    .expect("set");
    endpoint
}

/// The name the daemon makes its socket under.
fn new_path(endpoint: &DaemonEndpoint) -> PathBuf {
    endpoint.socket_path().with_file_name("tfiid.new")
}

/// The names in the socket directory, in order.
fn names_in(directory: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(directory)
        .expect("listed")
        .map(|entry| {
            let entry = entry.expect("an entry");
            entry.file_name().to_string_lossy().into_owned()
        })
        .collect();
    names.sort();
    names
}

/// Connects again and again until a connect succeeds, and says what broke
/// the promise, if anything did. `stale` is the inode of a socket no daemon
/// listens on, if one was there at the start: only it may refuse, and its
/// name is never missing.
fn watch_a_start(socket_path: &Path, stale: Option<u64>) -> Result<(), String> {
    for _ in 0..MOST_LOOKS {
        let seen = std::fs::symlink_metadata(socket_path).ok();
        if let Some(metadata) = &seen
            && Some(metadata.ino()) != stale
            && metadata.mode() & 0o777 != 0o600
        {
            return Err(format!("a new socket of mode {:o}", metadata.mode()));
        }
        match UnixStream::connect(socket_path) {
            Ok(_connected) => return Ok(()),
            Err(error) if error.kind() == ErrorKind::NotFound && stale.is_none() => {}
            // Refused after the stale socket was seen there: the refusal is
            // the stale socket's, as it was still in place at the look.
            Err(error)
                if error.kind() == ErrorKind::ConnectionRefused
                    && stale.is_some()
                    && seen.map(|metadata| metadata.ino()) == stale => {}
            Err(error) => return Err(format!("{error}, stale socket {stale:?}")),
        }
    }
    Err("no daemon was ever met".to_owned())
}

/// Starts a daemon while clients connect in tight loops.
fn assert_ready_when_seen(endpoint: &DaemonEndpoint, stale: Option<u64>) {
    let together = Arc::new(Barrier::new(CLIENTS + 1));
    let clients: Vec<_> = (0..CLIENTS)
        .map(|_| {
            let together = Arc::clone(&together);
            let socket_path = endpoint.socket_path().to_owned();
            std::thread::spawn(move || {
                together.wait();
                watch_a_start(&socket_path, stale)
            })
        })
        .collect();
    together.wait();
    let _daemon = UnixSocketListener::bind(endpoint, own_user()).expect("binds");
    for client in clients {
        assert_eq!(client.join().expect("a client"), Ok(()));
    }
}

#[tokio::test]
async fn a_new_daemons_socket_never_refuses_a_connection() {
    for _ in 0..STARTS {
        let scratch = ScratchDirectory::new();
        assert_ready_when_seen(&endpoint_in(&scratch), None);
    }
}

#[tokio::test]
async fn a_stale_socket_is_replaced_by_one_that_accepts_with_no_moment_between() {
    let scratch = ScratchDirectory::new();
    let endpoint = endpoint_in(&scratch);
    drop(UnixSocketListener::bind(&endpoint, own_user()).expect("binds"));
    for _ in 0..STARTS {
        let stale = std::fs::symlink_metadata(endpoint.socket_path())
            .expect("a daemon leaves its socket")
            .ino();
        assert_ready_when_seen(&endpoint, Some(stale));
    }
    assert_eq!(
        names_in(endpoint.socket_directory()),
        ["tfiid.lock", "tfiid.sock"]
    );
}

/// A renamed socket keeps the name it was bound under, which is what a peer
/// asking for the address reads; the peer check does not use it.
#[tokio::test]
async fn a_client_of_the_renamed_socket_is_known_by_its_user() {
    let scratch = ScratchDirectory::new();
    let endpoint = endpoint_in(&scratch);
    let mut daemon = UnixSocketListener::bind(&endpoint, own_user()).expect("binds");
    let client = UnixStream::connect(endpoint.socket_path()).expect("connects");
    let accepted = daemon.accept().await.expect("accepted");
    assert!(
        matches!(
            accepted.peer,
            tfiid_ipc::transport::PeerCredentials::User(user) if user == own_user()
        ),
        "the peer's user was not read"
    );
    if cfg!(target_os = "macos") {
        let address = client.peer_addr().expect("an address");
        assert_eq!(address.as_pathname(), Some(new_path(&endpoint).as_path()));
    }
}

#[tokio::test]
async fn a_socket_left_by_a_daemon_stopped_as_it_started_is_cleared_away() {
    let scratch = ScratchDirectory::new();
    let endpoint = endpoint_in(&scratch);
    drop(UnixListener::bind(new_path(&endpoint)).expect("binds"));
    let _daemon = UnixSocketListener::bind(&endpoint, own_user()).expect("binds");
    assert!(UnixStream::connect(endpoint.socket_path()).is_ok());
    assert_eq!(
        names_in(endpoint.socket_directory()),
        ["tfiid.lock", "tfiid.sock"]
    );
}

/// A file, a directory and a link, at the socket's name and at the name it
/// is made under, each stop the daemon and are left as they were.
#[tokio::test]
async fn anything_but_the_users_socket_is_refused_and_never_replaced() {
    for at_new_name in [false, true] {
        for kind in ["file", "directory", "link"] {
            let scratch = ScratchDirectory::new();
            let endpoint = endpoint_in(&scratch);
            let taken = if at_new_name {
                new_path(&endpoint)
            } else {
                endpoint.socket_path().to_owned()
            };
            // The link leads to a socket of the user's, which is no excuse.
            let elsewhere = scratch.path().join("e.sock");
            let _elsewhere = UnixListener::bind(&elsewhere).expect("binds");
            match kind {
                "file" => std::fs::write(&taken, b"mine").expect("written"),
                "directory" => std::fs::create_dir(&taken).expect("made"),
                _ => std::os::unix::fs::symlink(&elsewhere, &taken).expect("linked"),
            }
            let before = std::fs::symlink_metadata(&taken).expect("there").ino();
            let refused = UnixSocketListener::bind(&endpoint, own_user());
            assert!(
                matches!(refused, Err(BindError::SocketPathTaken)),
                "{kind} at {}",
                taken.display()
            );
            let after = std::fs::symlink_metadata(&taken)
                .expect("still there")
                .ino();
            assert_eq!(after, before, "{kind} at {}", taken.display());
            // The refused daemon leaves nothing of its own but the lock.
            let own_name = taken.file_name().expect("a name").to_string_lossy();
            assert_eq!(
                names_in(endpoint.socket_directory()),
                ["tfiid.lock", own_name.as_ref()]
            );
            assert!(UnixStream::connect(&elsewhere).is_ok(), "{kind}");
        }
    }
}

#[tokio::test]
async fn of_two_daemons_started_at_once_one_listens_and_the_other_changes_nothing() {
    for _ in 0..50 {
        let scratch = ScratchDirectory::new();
        let endpoint = endpoint_in(&scratch);
        let together = Barrier::new(2);
        let runtime = tokio::runtime::Handle::current();
        let start = || {
            let _context = runtime.enter();
            together.wait();
            UnixSocketListener::bind(&endpoint, own_user())
        };
        let (first, second) = std::thread::scope(|scope| {
            let first = scope.spawn(start);
            let second = scope.spawn(start);
            (first.join().expect("ran"), second.join().expect("ran"))
        });
        let refused = match (&first, &second) {
            (Ok(_), Err(refused)) | (Err(refused), Ok(_)) => refused,
            (Ok(_), Ok(_)) => panic!("two daemons listen"),
            (Err(_), Err(_)) => panic!("no daemon listens"),
        };
        assert!(
            matches!(refused, BindError::DaemonAlreadyListening),
            "{refused:?}"
        );
        assert!(UnixStream::connect(endpoint.socket_path()).is_ok());
        assert_eq!(
            names_in(endpoint.socket_directory()),
            ["tfiid.lock", "tfiid.sock"]
        );
    }
}

/// The longest path the endpoint takes still binds, though the socket is
/// made under another name first.
#[tokio::test]
async fn a_socket_path_of_the_longest_length_still_binds() {
    let scratch = ScratchDirectory::new();
    let base = scratch.path().join("d");
    let longest = tfii_client::endpoint::MAXIMUM_SOCKET_PATH_BYTES;
    let padding = longest - base.as_os_str().len() - "/tfiid.sock".len();
    let directory = PathBuf::from(format!("{}{}", base.display(), "d".repeat(padding)));
    let endpoint = DaemonEndpoint::at_socket_path(directory.join("tfiid.sock")).expect("fits");
    assert_eq!(endpoint.socket_path().as_os_str().len(), longest);
    let _daemon = UnixSocketListener::bind(&endpoint, own_user()).expect("binds");
    assert!(UnixStream::connect(endpoint.socket_path()).is_ok());
}
