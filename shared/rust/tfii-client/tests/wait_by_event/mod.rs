//! For the tests that only a change to a directory can end a wait.

use std::os::unix::net::UnixListener;
use std::path::Path;
use std::time::Duration;

use tfii_client::daemon_wait::DaemonWait;

/// Its pauses are far longer than any test allows, so none explains a wait
/// that ends in time.
pub const ONLY_THE_CHANGE: DaemonWait = DaemonWait {
    first_pause: Duration::from_secs(60),
    longest_pause: Duration::from_secs(60),
    give_up_after: Duration::from_secs(120),
};

/// Listens as the daemon does: under another name, then renamed.
pub fn listen_at(socket_path: &Path) -> UnixListener {
    let new_path = socket_path.with_extension("new");
    let listener = UnixListener::bind(&new_path).expect("binds");
    std::fs::rename(&new_path, socket_path).expect("renamed");
    listener
}
