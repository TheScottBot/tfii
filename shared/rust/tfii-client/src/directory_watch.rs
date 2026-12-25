//! Being told by macOS when the socket's directory changes, for the wait for
//! the daemon (`daemon_wait`). A `kqueue` watches the directory, and tokio
//! watches the queue, so a wait costs no thread and no polling, and dropping
//! it closes both descriptors.

use std::fs::{File, OpenOptions};
use std::future::Future;
use std::io::{Error, ErrorKind};
use std::os::fd::{AsRawFd, OwnedFd};
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;

use nix::libc::{O_DIRECTORY, O_EVTONLY, timespec};
use nix::sys::event::{EvFlags, EventFilter, FilterFlag, KEvent, Kqueue};
use tokio::io::Interest;
use tokio::io::unix::AsyncFd;

/// Starts watching `directory` now, and gives a future that ends when it has
/// changed since: an entry made, removed or renamed over another. Until the
/// directory exists, its nearest existing parent is watched instead, so the
/// caller watches again after each change.
///
/// A watch that cannot be made never ends, which leaves the caller its own
/// safety check.
pub(crate) fn next_change(directory: &Path) -> impl Future<Output = ()> + use<> {
    let watch = DirectoryWatch::nearest(directory);
    async move {
        let changed = match &watch {
            Ok(watch) => watch.changed().await.is_ok(),
            Err(_) => false,
        };
        if !changed {
            std::future::pending::<()>().await;
        }
    }
}

struct DirectoryWatch {
    queue: AsyncFd<OwnedFd>,
    /// Held, never read: closing it ends the watch.
    _directory: File,
}

impl DirectoryWatch {
    /// Watches `directory`, or its nearest existing parent.
    fn nearest(directory: &Path) -> std::io::Result<Self> {
        // A nearer directory made while the parent's watch was being set up
        // would go unseen, so it is looked for again after. Each pass
        // follows such a change, so there are at most about as many as
        // there are directories to make.
        for _ in directory.ancestors() {
            let nearest = nearest_existing(directory);
            match Self::of(nearest) {
                Ok(watch) if nearest_existing(directory) == nearest => return Ok(watch),
                Ok(_) => {}
                Err(error) if error.kind() == ErrorKind::NotFound => {}
                Err(error) => return Err(error),
            }
        }
        Err(Error::other("the directories keep changing"))
    }

    fn of(existing: &Path) -> std::io::Result<Self> {
        // Opened for events only, so it does not hold up an unmount.
        let directory = OpenOptions::new()
            .read(true)
            .custom_flags(O_EVTONLY | O_DIRECTORY)
            .open(existing)?;
        let descriptor = usize::try_from(directory.as_raw_fd()).map_err(Error::other)?;
        // A rename into the directory is a write to it. The directory itself
        // removed or renamed is a change too: the path then leads elsewhere.
        let changes = KEvent::new(
            descriptor,
            EventFilter::EVFILT_VNODE,
            EvFlags::EV_ADD | EvFlags::EV_CLEAR,
            FilterFlag::NOTE_WRITE | FilterFlag::NOTE_DELETE | FilterFlag::NOTE_RENAME,
            0,
            0,
        );
        let queue = Kqueue::new()?;
        queue.kevent(&[changes], &mut [], Some(AT_ONCE))?;
        #[expect(
            deprecated,
            reason = "deprecated for types that may misreport their descriptor; an OwnedFd \
                      always holds the one it reports, and the replacement is unsafe to call"
        )]
        let queue = AsyncFd::with_interest(OwnedFd::from(queue), Interest::READABLE)?;
        Ok(Self {
            queue,
            _directory: directory,
        })
    }

    /// Ends once the queue holds an event. The event is left in the queue:
    /// each watch is used for one change.
    async fn changed(&self) -> std::io::Result<()> {
        self.queue.readable().await.map(|_ready| ())
    }
}

/// Asks the queue without waiting on it.
const AT_ONCE: timespec = timespec {
    tv_sec: 0,
    tv_nsec: 0,
};

/// `directory`, or the nearest directory above it that exists.
fn nearest_existing(directory: &Path) -> &Path {
    directory
        .ancestors()
        .find(|ancestor| ancestor.is_dir())
        .unwrap_or(directory)
}
