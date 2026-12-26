//! An independent probe of what a wait that met its daemon leaves open
//! (test-T41): the connection and nothing else, whether it was met at the
//! first look or after a change, and nothing once that is closed. The only
//! test in its file, so nothing else in the process opens a descriptor.
#![cfg(target_os = "macos")]

mod wait_by_event;
mod wait_scratch;

use std::pin::pin;

use tfii_client::daemon_wait::connect_waiting;
use tfii_provider_contract::fixtures::listen_at;
use tfii_provider_contract::waits::within_backstop;
use wait_by_event::{ONLY_THE_CHANGE, look_once};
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
        let (stream, listener) = {
            let mut waiting = pin!(connect_waiting(&endpoint, &ONLY_THE_CHANGE, |failed| {
                panic!("{failed:?}")
            }));
            if late {
                look_once(waiting.as_mut()).await;
            }
            let listener = listen_at(&socket_path);
            let stream = within_backstop("the wait to connect", waiting).await;
            (stream, listener)
        };
        let stream = stream.unwrap_or_else(|error| panic!("round {round}: {error}"));
        assert_eq!(open_descriptors(), before + 2, "connected, round {round}");
        drop(stream);
        drop(listener);
        assert_eq!(open_descriptors(), before, "closed, round {round}");
    }
}
