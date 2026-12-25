//! Independent probes of how the daemon gives its socket its name
//! (test-T41): a daemon killed at any step of its start leaves names the next
//! one starts over, a daemon that is refused changes nothing of the one that
//! runs, and a refusal holds nothing once its cause is gone.
#![cfg(unix)]

use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};

use tfii_client::DaemonEndpoint;
use tfii_provider_contract::fixtures::ScratchDirectory;
use tfiid_ipc::peer::{PeerUser, current_user};
use tfiid_ipc::transport::{BindError, UnixSocketListener};

fn own_user() -> PeerUser {
    current_user().expect("own user")
}

fn endpoint_in(scratch: &ScratchDirectory) -> DaemonEndpoint {
    DaemonEndpoint::for_home_directory(scratch.path()).expect("a short scratch path")
}

fn new_path(endpoint: &DaemonEndpoint) -> PathBuf {
    endpoint.socket_directory().join("tfiid.new")
}

fn inode(path: &Path) -> Option<u64> {
    std::fs::symlink_metadata(path)
        .ok()
        .map(|found| found.ino())
}

/// A socket nothing listens on, as a killed daemon leaves.
fn leave_a_socket(path: &Path, mode: u32) {
    drop(UnixListener::bind(path).expect("binds"));
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).expect("set");
}

/// Killed after the lock, after the bind, after the mode, or after the
/// rename, with and without an older daemon's socket at the final name.
#[tokio::test]
async fn whatever_a_killed_daemon_left_the_next_one_listens() {
    for left_new in [None, Some(0o755), Some(0o600), Some(0o000)] {
        for left_stale in [false, true] {
            let what = format!("tfiid.new {left_new:?}, stale socket {left_stale}");
            let scratch = ScratchDirectory::new();
            let endpoint = endpoint_in(&scratch);
            // Makes the directory and the lock file as a daemon does.
            drop(UnixSocketListener::bind(&endpoint, own_user()).expect("binds"));
            if !left_stale {
                std::fs::remove_file(endpoint.socket_path()).expect("removed");
            }
            if let Some(mode) = left_new {
                leave_a_socket(&new_path(&endpoint), mode);
            }
            let _daemon = UnixSocketListener::bind(&endpoint, own_user())
                .unwrap_or_else(|refused| panic!("{what}: {refused:?}"));
            assert!(
                UnixStream::connect(endpoint.socket_path()).is_ok(),
                "{what}"
            );
            assert_eq!(inode(&new_path(&endpoint)), None, "{what}");
            let mode = std::fs::symlink_metadata(endpoint.socket_path())
                .expect("there")
                .mode();
            assert_eq!(mode & 0o777, 0o600, "{what}");
        }
    }
}

/// The lock comes before either name is touched: a second daemon leaves the
/// first one's socket, and a `tfiid.new` it may be about to rename.
#[tokio::test]
async fn a_second_daemon_touches_neither_name_while_the_first_holds_the_lock() {
    let scratch = ScratchDirectory::new();
    let endpoint = endpoint_in(&scratch);
    let _first = UnixSocketListener::bind(&endpoint, own_user()).expect("binds");
    leave_a_socket(&new_path(&endpoint), 0o600);
    let before = (inode(endpoint.socket_path()), inode(&new_path(&endpoint)));
    for _ in 0..20 {
        let second = UnixSocketListener::bind(&endpoint, own_user());
        assert!(matches!(second, Err(BindError::DaemonAlreadyListening)));
    }
    let after = (inode(endpoint.socket_path()), inode(&new_path(&endpoint)));
    assert_eq!(after, before);
    assert!(UnixStream::connect(endpoint.socket_path()).is_ok());
}

/// A refused start gives the lock and its socket up, so the same process can
/// start once whatever was in the way is gone.
#[tokio::test]
async fn a_refused_start_holds_nothing_once_its_cause_is_gone() {
    for at_new_name in [false, true] {
        let scratch = ScratchDirectory::new();
        let endpoint = endpoint_in(&scratch);
        drop(UnixSocketListener::bind(&endpoint, own_user()).expect("binds"));
        let taken = if at_new_name {
            new_path(&endpoint)
        } else {
            std::fs::remove_file(endpoint.socket_path()).expect("removed");
            endpoint.socket_path().to_owned()
        };
        std::fs::write(&taken, b"mine").expect("written");
        let refused = UnixSocketListener::bind(&endpoint, own_user());
        assert!(matches!(refused, Err(BindError::SocketPathTaken)));
        assert_eq!(std::fs::read(&taken).expect("still there"), b"mine");
        std::fs::remove_file(&taken).expect("removed");
        let _daemon = UnixSocketListener::bind(&endpoint, own_user()).expect("binds");
        assert!(UnixStream::connect(endpoint.socket_path()).is_ok());
    }
}
