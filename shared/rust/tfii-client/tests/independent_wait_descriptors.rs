//! An independent probe of what a wait that met its daemon leaves open
//! (test-T41): the connection and nothing else, whether it was met at the
//! first look or after a change, and nothing once that is closed. The only
//! test in its file, so nothing else in the process opens a descriptor.
#![cfg(target_os = "macos")]

mod wait_by_event;
mod wait_scratch;

use std::time::Duration;

use tfii_client::daemon_wait::connect_waiting;
use wait_by_event::{ONLY_THE_CHANGE, listen_at};
use wait_scratch::Scratch;

fn open_descriptors() -> usize {
    std::fs::read_dir("/dev/fd").expect("listed").count()
}

#[tokio::test]
async fn a_wait_that_connects_leaves_only_its_connection_open() {
    let scratch = Scratch::new();
    let endpoint = scratch.endpoint("s.sock");
    let socket_path = scratch.path().join("s.sock");
    let before = open_descriptors();
    for round in 0..20 {
        // Even rounds find a daemon listening; odd ones meet it late.
        let late = round % 2 == 1;
        let listen = || listen_at(&socket_path);
        let already = (!late).then(&listen);
        let (stream, listener) = tokio::join!(
            connect_waiting(&endpoint, &ONLY_THE_CHANGE, |failed| panic!("{failed:?}")),
            async {
                tokio::time::sleep(Duration::from_millis(10)).await;
                already.unwrap_or_else(&listen)
            }
        );
        let stream = stream.unwrap_or_else(|error| panic!("round {round}: {error}"));
        assert_eq!(open_descriptors(), before + 2, "connected, round {round}");
        drop(stream);
        drop(listener);
        assert_eq!(open_descriptors(), before, "closed, round {round}");
    }
}
