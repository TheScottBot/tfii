//! Independent probes of what wakes the wait for the daemon (test-T41),
//! against real sockets and the real clock. No pause ends within a probe, so
//! only a change to a directory can explain a wait that ends in time. The
//! daemon is ready at many different moments around the watch and the
//! connect, and the directories above its socket are removed, moved and
//! linked while the wait goes on.
#![cfg(target_os = "macos")]

mod wait_by_event;
mod wait_scratch;

use std::os::unix::fs::symlink;
use std::os::unix::net::UnixStream;
use std::time::{Duration, Instant};

use tfii_client::DaemonEndpoint;
use tfii_client::daemon_wait::{DaemonWait, connect_waiting};
use wait_by_event::{ONLY_THE_CHANGE, listen_at};
use wait_scratch::Scratch;

/// Long for a busy machine, and far shorter than any pause.
const PROMPT: Duration = Duration::from_secs(10);

/// Daemons started at each kind of socket path, each a little later after
/// the wait began than the one before.
const STARTS: u32 = 100;

/// How much later: 100 starts reach 3 ms, past the first watch and connect.
const STEP: Duration = Duration::from_micros(30);

/// Spins, as a sleep is far coarser than [`STEP`].
fn spin_for(time: Duration) {
    let started = Instant::now();
    while started.elapsed() < time {
        std::hint::spin_loop();
    }
}

/// Waits at `endpoint` while `daemon` runs on a thread of its own.
async fn assert_met<Ready: Send + 'static>(
    endpoint: &DaemonEndpoint,
    what: &str,
    daemon: impl FnOnce() -> Ready + Send + 'static,
) {
    let starting = std::thread::spawn(daemon);
    let waited = tokio::time::timeout(
        PROMPT,
        connect_waiting(endpoint, &ONLY_THE_CHANGE, |failed| panic!("{failed:?}")),
    )
    .await;
    let _ready = starting.join().expect("the daemon started");
    let connected = waited.unwrap_or_else(|_| panic!("{what}: no change woke the wait"));
    assert!(connected.is_ok(), "{what}: {:?}", connected.err());
}

#[tokio::test]
async fn a_daemon_ready_at_any_moment_of_the_first_look_is_met() {
    let scratch = Scratch::new();
    for start in 0..STARTS {
        let endpoint = scratch.endpoint(&format!("{start}.sock"));
        let socket_path = endpoint.socket_path().to_owned();
        assert_met(&endpoint, &format!("start {start}"), move || {
            spin_for(STEP * start);
            listen_at(&socket_path)
        })
        .await;
    }
}

/// The rename replaces a name already there, so the directory's list of
/// names is the same after it: the change must be told all the same.
#[tokio::test]
async fn a_stale_socket_replaced_at_any_moment_is_told_each_time() {
    let scratch = Scratch::new();
    let endpoint = scratch.endpoint("s.sock");
    drop(listen_at(endpoint.socket_path()));
    for start in 0..STARTS {
        let socket_path = endpoint.socket_path().to_owned();
        // Dropped at the end of each round, which leaves the next one's
        // stale socket.
        assert_met(&endpoint, &format!("start {start}"), move || {
            spin_for(STEP * start);
            listen_at(&socket_path)
        })
        .await;
    }
}

/// Every directory made at once with the socket, at every moment of the
/// first look: the watch moves down as they appear.
#[tokio::test]
async fn directories_and_a_daemon_made_at_any_moment_are_met() {
    let scratch = Scratch::new();
    for start in 0..STARTS {
        let endpoint = scratch.endpoint(&format!("{start}/a/b/s.sock"));
        let socket_path = endpoint.socket_path().to_owned();
        let directory = endpoint.socket_directory().to_owned();
        assert_met(&endpoint, &format!("start {start}"), move || {
            spin_for(STEP * start);
            std::fs::create_dir_all(&directory).expect("made");
            listen_at(&socket_path)
        })
        .await;
    }
}

#[tokio::test]
async fn directories_removed_from_above_and_made_again_are_followed() {
    let scratch = Scratch::new();
    let endpoint = scratch.endpoint("one/two/s.sock");
    let socket_path = endpoint.socket_path().to_owned();
    let directory = endpoint.socket_directory().to_owned();
    let top = scratch.path().join("one");
    std::fs::create_dir_all(&directory).expect("made");
    drop(listen_at(&socket_path));
    assert_met(&endpoint, "removed from above", move || {
        std::thread::sleep(Duration::from_millis(50));
        std::fs::remove_dir_all(&top).expect("removed");
        std::thread::sleep(Duration::from_millis(50));
        std::fs::create_dir_all(&directory).expect("made");
        listen_at(&socket_path)
    })
    .await;
}

#[tokio::test]
async fn a_socket_directory_moved_away_and_replaced_is_followed() {
    let scratch = Scratch::new();
    let endpoint = scratch.endpoint("one/s.sock");
    let socket_path = endpoint.socket_path().to_owned();
    let directory = endpoint.socket_directory().to_owned();
    let away = scratch.path().join("away");
    std::fs::create_dir(&directory).expect("made");
    assert_met(&endpoint, "moved away", move || {
        std::thread::sleep(Duration::from_millis(50));
        std::fs::rename(&directory, &away).expect("moved");
        std::fs::create_dir(&directory).expect("made");
        listen_at(&socket_path)
    })
    .await;
}

/// A user may keep the folder above the socket's elsewhere, behind a link.
#[tokio::test]
async fn a_daemon_behind_a_linked_parent_is_met() {
    let scratch = Scratch::new();
    std::fs::create_dir_all(scratch.path().join("real/two")).expect("made");
    symlink(scratch.path().join("real"), scratch.path().join("one")).expect("linked");
    let endpoint = scratch.endpoint("one/two/s.sock");
    let socket_path = endpoint.socket_path().to_owned();
    assert_met(&endpoint, "a linked parent", move || {
        std::thread::sleep(Duration::from_millis(50));
        listen_at(&socket_path)
    })
    .await;
}

/// A full listen queue changes nothing in the directory, so only the slow
/// look meets a running daemon again once its queue has room.
#[tokio::test]
async fn a_full_listen_queue_is_met_by_the_slow_look() {
    let scratch = Scratch::new();
    let endpoint = scratch.endpoint("s.sock");
    let listener = listen_at(endpoint.socket_path());
    let mut queued = Vec::new();
    while let Ok(client) = UnixStream::connect(endpoint.socket_path()) {
        queued.push(client);
        assert!(queued.len() < 10_000, "the queue never fills");
    }
    let slow_look = Duration::from_millis(400);
    let wait = DaemonWait {
        first_pause: slow_look,
        longest_pause: slow_look,
        give_up_after: PROMPT,
    };
    let accepting = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(100));
        listener.accept().expect("accepted");
        listener
    });
    let started = Instant::now();
    let outcome = connect_waiting(&endpoint, &wait, |failed| panic!("{failed:?}")).await;
    assert!(outcome.is_ok(), "{:?}", outcome.err());
    assert!(started.elapsed() >= slow_look, "{:?}", started.elapsed());
    drop(accepting.join().expect("accepted"));
}
