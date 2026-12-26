//! A wait for the daemon that is dropped, or ends, closes every descriptor
//! it opened. The only test in its file, so nothing else in the process
//! opens or closes one meanwhile.
#![cfg(target_os = "macos")]

mod wait_by_event;

use std::time::Duration;

use tfii_client::DaemonEndpoint;
use tfii_client::daemon_wait::{DaemonWait, connect_waiting};
use tfii_provider_contract::fixtures::listen_at;
use wait_by_event::{ONLY_THE_CHANGE, look_once};

fn open_descriptors() -> usize {
    std::fs::read_dir("/dev/fd").expect("listed").count()
}

/// The clock is paused, so the wait that gives up does so at once.
#[tokio::test(start_paused = true)]
async fn a_wait_that_is_dropped_or_gives_up_leaves_no_descriptor_open() {
    let directory = std::env::temp_dir().join(format!("t41-descriptors-{}", std::process::id()));
    std::fs::create_dir_all(&directory).expect("a scratch directory");
    let endpoint = DaemonEndpoint::at_socket_path(directory.join("s.sock")).expect("short");
    // A stale socket, so each look opens one of its own and is refused.
    drop(listen_at(endpoint.socket_path()));
    let wait = DaemonWait {
        give_up_after: Duration::from_millis(20),
        ..ONLY_THE_CHANGE
    };
    let before = open_descriptors();
    for round in 0..20 {
        let mut waiting = Box::pin(connect_waiting(&endpoint, &ONLY_THE_CHANGE, |failed| {
            panic!("{failed:?}")
        }));
        look_once(waiting.as_mut()).await;
        assert!(open_descriptors() > before, "nothing was watching");
        drop(waiting);
        assert_eq!(open_descriptors(), before, "dropped, round {round}");
        assert!(connect_waiting(&endpoint, &wait, |_| {}).await.is_err());
        assert_eq!(open_descriptors(), before, "gave up, round {round}");
    }
    std::fs::remove_dir_all(&directory).expect("removed");
}
