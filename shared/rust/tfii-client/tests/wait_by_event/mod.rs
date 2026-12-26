//! For the tests that only a change to a directory can end a wait.

use std::future::{Future, poll_fn};
use std::pin::Pin;
use std::task::Poll;
use std::time::Duration;

use tfii_client::daemon_wait::DaemonWait;

/// Its pauses outlast every test's backstop, so none explains a wait that
/// ends.
pub const ONLY_THE_CHANGE: DaemonWait = DaemonWait {
    first_pause: Duration::from_secs(3600),
    longest_pause: Duration::from_secs(3600),
    give_up_after: Duration::from_secs(7200),
};

/// Takes the wait past its first look and into its first pause. One poll
/// does: a connect to a socket nobody listens on is refused there and then.
pub async fn look_once(mut waiting: Pin<&mut impl Future>) {
    let polled = poll_fn(|context| Poll::Ready(waiting.as_mut().poll(context).is_pending()));
    assert!(polled.await, "the first look ended the wait");
}
