//! Being told by macOS when something on the disk changes: the socket's
//! directory, for the wait for the daemon (`daemon_wait`), or one file, for
//! a program that reads it again after each change ([`next_file_change`]). A
//! `kqueue` watches the disk, and tokio watches the queue, so a wait costs no
//! thread and no polling, and dropping it closes every descriptor.

use std::fs::{File, OpenOptions};
use std::future::Future;
use std::io::{Error, ErrorKind};
use std::os::fd::{AsRawFd, OwnedFd};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

use nix::libc::{O_DIRECTORY, O_EVTONLY, O_NONBLOCK, timespec};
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
    ended_by(DiskWatch::new().and_then(|mut watch| {
        watch.add_nearest_directory(directory)?;
        watch.started()
    }))
}

/// Starts watching the file at `path` now, and gives a future that ends when
/// it may have changed since: written in place, removed, made, replaced by a
/// rename, or its permissions changed. Where `path` is a symbolic link, the
/// link and what it leads to are both watched. Another change in the same
/// directory ends it too, so the caller compares what it reads, and watches
/// again, before it reads, after each change.
///
/// Not told: a directory higher up replaced, or a link among the directories
/// pointed elsewhere; permission taken from or given to a directory; a change
/// to a file or in a directory while this user may not read it; and a change
/// made by another computer to a shared disk. A watch that cannot be made
/// never ends. So the caller keeps a slow look of its own.
pub fn next_file_change(path: &Path) -> impl Future<Output = ()> + use<> {
    ended_by(DiskWatch::new().and_then(|mut watch| {
        watch.add_file(path);
        watch.started()
    }))
}

async fn ended_by(watch: std::io::Result<StartedWatch>) {
    let changed = match &watch {
        Ok(watch) => watch.changed().await.is_ok(),
        Err(_) => false,
    };
    if !changed {
        std::future::pending::<()>().await;
    }
}

/// The most links followed from one path, as many as macOS itself follows.
const MOST_LINKS: usize = 32;

/// The changes told of a directory. A rename into it is a write to it. The
/// directory itself removed or renamed is a change too: the path then leads
/// elsewhere.
const DIRECTORY_CHANGES: FilterFlag = FilterFlag::NOTE_WRITE
    .union(FilterFlag::NOTE_DELETE)
    .union(FilterFlag::NOTE_RENAME);

/// The changes told of a file: those of a directory, and its length and its
/// permissions.
const FILE_CHANGES: FilterFlag = DIRECTORY_CHANGES
    .union(FilterFlag::NOTE_EXTEND)
    .union(FilterFlag::NOTE_ATTRIB);

/// A queue being told what to watch.
struct DiskWatch {
    queue: Kqueue,
    /// Held, never read: closing one ends its part of the watch.
    watched: Vec<File>,
}

impl DiskWatch {
    fn new() -> std::io::Result<Self> {
        Ok(Self {
            queue: Kqueue::new()?,
            watched: Vec::new(),
        })
    }

    /// Watches `directory`, or its nearest existing parent.
    fn add_nearest_directory(&mut self, directory: &Path) -> std::io::Result<()> {
        // A nearer directory made while the parent's watch was being set up
        // would go unseen, so it is looked for again after. Each pass
        // follows such a change, so there are at most about as many as
        // there are directories to make.
        for _ in directory.ancestors() {
            let nearest = nearest_existing(directory);
            match self.opened(nearest, O_DIRECTORY, DIRECTORY_CHANGES) {
                Ok(opened) if nearest_existing(directory) == nearest => {
                    self.watched.push(opened);
                    return Ok(());
                }
                Ok(_) => {}
                Err(error) if error.kind() == ErrorKind::NotFound => {}
                Err(error) => return Err(error),
            }
        }
        Err(Error::other("the directories keep changing"))
    }

    /// Watches the directory of `path`, that of each link it leads through,
    /// and the file at the end. Each directory is watched before the name in
    /// it is followed, so a name changed meanwhile is told. A directory that
    /// may not be read is left out, and the rest are watched all the same.
    fn add_file(&mut self, path: &Path) {
        let mut name = PathBuf::from(path);
        for _ in 0..=MOST_LINKS {
            let directory = name.parent().unwrap_or(Path::new("/")).to_owned();
            let _ = self.add_nearest_directory(&directory);
            let Ok(target) = std::fs::read_link(&name) else {
                break;
            };
            name = directory.join(target);
        }
        // A file that is missing, or that may not be read, has only its
        // directories watched. One that is no regular file is not waited on.
        if let Ok(opened) = self.opened(path, O_NONBLOCK, FILE_CHANGES) {
            self.watched.push(opened);
        }
    }

    /// Opens what is at `existing` and has the queue told of its `changes`,
    /// until the opened file is closed.
    fn opened(
        &self,
        existing: &Path,
        open_flags: i32,
        changes: FilterFlag,
    ) -> std::io::Result<File> {
        // Opened for events only, so it does not hold up an unmount.
        let opened = OpenOptions::new()
            .read(true)
            .custom_flags(O_EVTONLY | open_flags)
            .open(existing)?;
        let descriptor = usize::try_from(opened.as_raw_fd()).map_err(Error::other)?;
        let changes = KEvent::new(
            descriptor,
            EventFilter::EVFILT_VNODE,
            EvFlags::EV_ADD | EvFlags::EV_CLEAR,
            changes,
            0,
            0,
        );
        self.queue.kevent(&[changes], &mut [], Some(AT_ONCE))?;
        Ok(opened)
    }

    fn started(self) -> std::io::Result<StartedWatch> {
        #[expect(
            deprecated,
            reason = "deprecated for types that may misreport their descriptor; an OwnedFd \
                      always holds the one it reports, and the replacement is unsafe to call"
        )]
        let queue = AsyncFd::with_interest(OwnedFd::from(self.queue), Interest::READABLE)?;
        Ok(StartedWatch {
            queue,
            _watched: self.watched,
        })
    }
}

/// A queue that tokio watches in its turn.
struct StartedWatch {
    queue: AsyncFd<OwnedFd>,
    _watched: Vec<File>,
}

impl StartedWatch {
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
