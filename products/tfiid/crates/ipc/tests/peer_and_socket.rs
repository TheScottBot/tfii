//! The socket's directory and file permissions, and the peer user check
//! (section 11, section 22).
#![cfg(unix)]

mod common;

use std::os::unix::fs::{MetadataExt, PermissionsExt};

use common::{start_daemon_with, test_bounds};
use tfii_client::DaemonEndpoint;
use tfii_provider_contract::fixtures::ScratchDirectory;
use tfiid_ipc::events::RefusalCategory;
use tfiid_ipc::peer::{PeerUser, current_user};
use tfiid_ipc::transport::{BindError, UnixSocketListener};

/// An endpoint whose socket directory already exists with `mode`.
fn existing_socket_directory(mode: u32) -> (ScratchDirectory, DaemonEndpoint) {
    let scratch = ScratchDirectory::new();
    let endpoint = DaemonEndpoint::for_home_directory(scratch.path()).expect("short");
    std::fs::create_dir_all(endpoint.socket_directory()).expect("made");
    std::fs::set_permissions(
        endpoint.socket_directory(),
        std::fs::Permissions::from_mode(mode),
    )
    .expect("set");
    (scratch, endpoint)
}

fn mode_of(path: &std::path::Path) -> u32 {
    std::fs::symlink_metadata(path)
        .expect("exists")
        .permissions()
        .mode()
        & 0o777
}

#[tokio::test]
async fn the_socket_directory_is_0700_and_the_socket_0600_and_both_are_the_users() {
    let scratch = ScratchDirectory::new();
    let endpoint = DaemonEndpoint::for_home_directory(scratch.path()).expect("short");
    let user = current_user().expect("own user");
    let _listener = UnixSocketListener::bind(&endpoint, user).expect("binds");
    assert_eq!(mode_of(endpoint.socket_directory()), 0o700);
    assert_eq!(mode_of(endpoint.socket_path()), 0o600);
    let directory = std::fs::metadata(endpoint.socket_directory()).expect("exists");
    assert_eq!(directory.uid(), user.user_id);
}

#[tokio::test]
async fn an_existing_directory_others_can_enter_is_refused_not_used() {
    let (_scratch, endpoint) = existing_socket_directory(0o755);
    let user = current_user().expect("own user");
    assert!(matches!(
        UnixSocketListener::bind(&endpoint, user),
        Err(BindError::DirectoryNotPrivate { mode: 0o755 })
    ));
    assert!(!endpoint.socket_path().exists());
}

#[tokio::test]
async fn a_socket_directory_that_is_a_link_is_refused() {
    let scratch = ScratchDirectory::new();
    let endpoint = DaemonEndpoint::for_home_directory(scratch.path()).expect("short");
    let elsewhere = scratch.path().join("elsewhere");
    std::fs::create_dir(&elsewhere).expect("made");
    std::fs::set_permissions(&elsewhere, std::fs::Permissions::from_mode(0o700)).expect("set");
    std::fs::create_dir_all(endpoint.socket_directory().parent().expect("a parent")).expect("made");
    std::os::unix::fs::symlink(&elsewhere, endpoint.socket_directory()).expect("linked");
    let user = current_user().expect("own user");
    assert!(matches!(
        UnixSocketListener::bind(&endpoint, user),
        Err(BindError::DirectoryIsALink)
    ));
}

#[tokio::test]
async fn a_directory_owned_by_another_user_is_refused() {
    let (_scratch, endpoint) = existing_socket_directory(0o700);
    let own = current_user().expect("own user");
    let someone_else = PeerUser {
        user_id: own.user_id + 1,
    };
    assert!(matches!(
        UnixSocketListener::bind(&endpoint, someone_else),
        Err(BindError::DirectoryOwnedByAnotherUser)
    ));
}

#[tokio::test]
async fn a_stale_socket_is_replaced_and_a_live_daemons_socket_is_never_taken() {
    let scratch = ScratchDirectory::new();
    let endpoint = DaemonEndpoint::for_home_directory(scratch.path()).expect("short");
    let user = current_user().expect("own user");
    let live = UnixSocketListener::bind(&endpoint, user).expect("binds");
    assert!(matches!(
        UnixSocketListener::bind(&endpoint, user),
        Err(BindError::DaemonAlreadyListening)
    ));
    // Dropping the listener leaves its socket file behind, as a crash would.
    drop(live);
    assert!(endpoint.socket_path().exists());
    let _replacement =
        UnixSocketListener::bind(&endpoint, user).expect("a stale socket is replaced");
    assert_eq!(mode_of(endpoint.socket_path()), 0o600);
}

#[tokio::test]
async fn a_directory_at_the_lock_path_is_refused_as_the_lock_path_taken() {
    let (_scratch, endpoint) = existing_socket_directory(0o700);
    let lock_path = endpoint.socket_path().with_file_name("tfiid.lock");
    std::fs::create_dir(&lock_path).expect("a directory");
    let user = current_user().expect("own user");
    assert!(matches!(
        UnixSocketListener::bind(&endpoint, user),
        Err(BindError::LockPathTaken)
    ));
    assert!(lock_path.is_dir());
}

#[tokio::test]
async fn a_file_that_is_not_a_socket_at_the_socket_path_is_refused_not_deleted() {
    let (_scratch, endpoint) = existing_socket_directory(0o700);
    std::fs::write(endpoint.socket_path(), b"not a socket").expect("written");
    let user = current_user().expect("own user");
    assert!(matches!(
        UnixSocketListener::bind(&endpoint, user),
        Err(BindError::SocketPathTaken)
    ));
    assert_eq!(
        std::fs::read(endpoint.socket_path()).expect("still there"),
        b"not a socket"
    );
}

#[tokio::test]
async fn a_connection_from_another_user_is_refused_at_the_peer_check() {
    let own = current_user().expect("own user");
    let test = start_daemon_with(
        test_bounds(),
        Some(PeerUser {
            user_id: own.user_id + 1,
        }),
    );
    assert!(test.try_consumer().await.is_err());
    test.wait_for(|daemon| {
        daemon
            .counters()
            .refusals(RefusalCategory::PeerUserMismatch)
            == 1
    })
    .await;
    assert_eq!(
        test.daemon
            .counters()
            .connections(tfiid_ipc::events::ConnectionRole::Consumer),
        0
    );
}

#[tokio::test]
async fn a_connection_from_the_daemons_own_user_is_accepted() {
    let own = current_user().expect("own user");
    let test = start_daemon_with(test_bounds(), Some(own));
    assert!(test.try_consumer().await.is_ok());
}

#[tokio::test]
async fn a_connection_closed_before_its_peer_check_has_its_own_category() {
    let test = common::start_daemon_reporting(
        test_bounds(),
        Some(tfiid_ipc::transport::PeerCredentials::ClosedBeforeCheck),
    );
    assert!(test.try_consumer().await.is_err());
    test.wait_for(|daemon| {
        daemon
            .counters()
            .refusals(RefusalCategory::ConnectionClosedBeforeCheck)
            == 1
    })
    .await;
    assert_eq!(
        test.daemon
            .counters()
            .refusals(RefusalCategory::PeerUserUnknown),
        0
    );
}
