//! A wait for the daemon that is dropped, or ends, closes every descriptor
//! it opened. The only test in its file, so nothing else in the process
//! opens or closes one meanwhile.
#![cfg(target_os = "macos")]

use std::time::Duration;

use tfii_client::DaemonEndpoint;
use tfii_client::daemon_wait::{DaemonWait, connect_waiting};

fn open_descriptors() -> usize {
    std::fs::read_dir("/dev/fd").expect("listed").count()
}

#[tokio::test]
async fn a_wait_that_is_dropped_or_gives_up_leaves_no_descriptor_open() {
    let directory = std::env::temp_dir().join(format!("t41-descriptors-{}", std::process::id()));
    std::fs::create_dir_all(&directory).expect("a scratch directory");
    let endpoint = DaemonEndpoint::at_socket_path(directory.join("s.sock")).expect("short");
    let wait = DaemonWait {
        first_pause: Duration::from_secs(20),
        longest_pause: Duration::from_secs(20),
        give_up_after: Duration::from_millis(20),
    };
    let unbounded = DaemonWait {
        give_up_after: Duration::from_secs(60),
        ..wait
    };
    let before = open_descriptors();
    for round in 0..20 {
        let mut waiting = Box::pin(connect_waiting(&endpoint, &unbounded, |failed| {
            panic!("{failed:?}")
        }));
        let stopped = tokio::time::timeout(Duration::from_millis(5), &mut waiting).await;
        assert!(stopped.is_err());
        assert!(open_descriptors() > before, "nothing was watching");
        drop(waiting);
        assert_eq!(open_descriptors(), before, "dropped, round {round}");
        assert!(connect_waiting(&endpoint, &wait, |_| {}).await.is_err());
        assert_eq!(open_descriptors(), before, "gave up, round {round}");
    }
    std::fs::remove_dir_all(&directory).expect("removed");
}
