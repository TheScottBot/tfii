//! The daemon's side of the transport, behind one interface (section 11), so
//! everything above it is the same on every platform. macOS listens on a Unix
//! domain socket; Windows refuses loudly until the named pipe of WD15 is
//! built.

use std::future::Future;

use tfii_client::transport::{TransportStream, TransportUnavailable};

pub use crate::peer::PeerCredentials;
#[cfg(windows)]
use crate::peer::PeerUser;
#[cfg(windows)]
use tfii_client::DaemonEndpoint;

/// One accepted connection and the user the kernel says is at its other end.
pub struct AcceptedConnection<Stream> {
    pub stream: Stream,
    /// The peer's user, or why it is not known; the peer check refuses
    /// every peer that is not the daemon's own user.
    pub peer: PeerCredentials,
}

/// Something the daemon accepts connections from.
pub trait ConnectionListener: Send + 'static {
    type Stream: TransportStream + Sync;

    /// The next connection.
    fn accept(
        &mut self,
    ) -> impl Future<Output = std::io::Result<AcceptedConnection<Self::Stream>>> + Send;
}

/// Why the daemon could not start listening.
#[derive(Debug)]
pub enum BindError {
    /// The socket directory exists with a mode other than 0700. It is not
    /// changed silently: someone made it that way, and the author decides.
    DirectoryNotPrivate {
        mode: u32,
    },
    /// The socket directory belongs to another user.
    DirectoryOwnedByAnotherUser,
    /// The socket directory is a symbolic link, which could lead anywhere.
    DirectoryIsALink,
    /// Something other than a socket is at the socket path. Never deleted.
    SocketPathTaken,
    /// Something other than a plain file, such as a link or a directory, is
    /// at the daemon lock's path. Never followed or deleted.
    LockPathTaken,
    /// Another daemon holds the daemon lock beside the socket.
    DaemonAlreadyListening,
    TransportUnavailable(TransportUnavailable),
    Io(std::io::Error),
}

impl std::fmt::Display for BindError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::DirectoryNotPrivate { mode } => write!(
                formatter,
                "the socket directory has mode {mode:o}, not 700; refusing to use it"
            ),
            Self::DirectoryOwnedByAnotherUser => {
                write!(formatter, "the socket directory belongs to another user")
            }
            Self::DirectoryIsALink => write!(formatter, "the socket directory is a link"),
            Self::LockPathTaken => write!(
                formatter,
                "something other than a plain file is at the daemon lock file, tfiid.lock"
            ),
            Self::SocketPathTaken => {
                write!(
                    formatter,
                    "something other than a socket is at the socket path"
                )
            }
            Self::DaemonAlreadyListening => {
                write!(
                    formatter,
                    "another daemon holds the daemon lock and is listening"
                )
            }
            Self::TransportUnavailable(unavailable) => write!(formatter, "{unavailable}"),
            Self::Io(io_error) => write!(formatter, "{io_error}"),
        }
    }
}

impl std::error::Error for BindError {}

#[cfg(unix)]
pub use unix_socket::UnixSocketListener;

#[cfg(unix)]
mod unix_socket {
    use std::os::unix::fs::{
        DirBuilderExt, FileTypeExt, MetadataExt, OpenOptionsExt, PermissionsExt,
    };
    use std::path::{Path, PathBuf};

    use tfii_client::DaemonEndpoint;
    use tokio::net::{UnixListener, UnixStream};

    use super::{AcceptedConnection, BindError, ConnectionListener};
    use crate::peer::{PeerUser, PeerUserCheck};

    /// Only the user may enter the directory, and only the user may read and
    /// write the socket (section 11).
    const DIRECTORY_MODE: u32 = 0o700;
    const SOCKET_MODE: u32 = 0o600;

    /// The lock file beside the socket. The daemon holding an exclusive lock
    /// on it is the only one that may replace or bind the socket, and it
    /// holds the lock for its lifetime; the kernel releases it when the
    /// process ends, however it ends.
    pub const LOCK_FILE_NAME: &str = "tfiid.lock";

    /// The daemon's Unix domain socket.
    pub struct UnixSocketListener {
        listener: UnixListener,
        socket_path: PathBuf,
        /// Held, never read: dropping it releases the lock.
        _daemon_lock: std::fs::File,
    }

    impl UnixSocketListener {
        /// Prepares the directory, replaces a stale socket, binds and
        /// restricts the socket.
        ///
        /// # Errors
        ///
        /// As [`BindError`].
        pub fn bind(endpoint: &DaemonEndpoint, daemon_user: PeerUser) -> Result<Self, BindError> {
            prepare_directory(endpoint.socket_directory(), daemon_user)?;
            let daemon_lock = take_daemon_lock(endpoint.socket_directory())?;
            remove_stale_socket(endpoint.socket_path(), daemon_user)?;
            let listener = UnixListener::bind(endpoint.socket_path()).map_err(BindError::Io)?;
            // Between bind and this call the socket has the umask's mode, but
            // only the user can enter its directory, so nobody else can
            // reach it in that moment.
            std::fs::set_permissions(
                endpoint.socket_path(),
                std::fs::Permissions::from_mode(SOCKET_MODE),
            )
            .map_err(BindError::Io)?;
            Ok(Self {
                listener,
                _daemon_lock: daemon_lock,
                socket_path: endpoint.socket_path().to_path_buf(),
            })
        }

        #[must_use]
        pub fn socket_path(&self) -> &Path {
            &self.socket_path
        }
    }

    impl ConnectionListener for UnixSocketListener {
        type Stream = UnixStream;

        async fn accept(&mut self) -> std::io::Result<AcceptedConnection<UnixStream>> {
            let (stream, _) = self.listener.accept().await?;
            let peer = PeerUserCheck::credentials_from(
                stream.peer_cred().map(|credentials| credentials.uid()),
            );
            Ok(AcceptedConnection { stream, peer })
        }
    }

    /// Makes the directory 0700 if it is missing, and otherwise checks it
    /// is a real directory, the daemon user's own, and 0700. An existing
    /// directory is never loosened or tightened silently.
    fn prepare_directory(directory: &Path, daemon_user: PeerUser) -> Result<(), BindError> {
        if let Some(parent) = directory.parent() {
            std::fs::create_dir_all(parent).map_err(BindError::Io)?;
        }
        match std::fs::DirBuilder::new()
            .mode(DIRECTORY_MODE)
            .create(directory)
        {
            Ok(()) => {
                // The umask may have narrowed the mode further; set it
                // exactly, on the directory just made.
                std::fs::set_permissions(
                    directory,
                    std::fs::Permissions::from_mode(DIRECTORY_MODE),
                )
                .map_err(BindError::Io)?;
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(BindError::Io(error)),
        }
        let metadata = std::fs::symlink_metadata(directory).map_err(BindError::Io)?;
        if metadata.file_type().is_symlink() {
            return Err(BindError::DirectoryIsALink);
        }
        if !metadata.is_dir() {
            return Err(BindError::SocketPathTaken);
        }
        if metadata.uid() != daemon_user.user_id {
            return Err(BindError::DirectoryOwnedByAnotherUser);
        }
        let mode = metadata.permissions().mode() & 0o777;
        if mode != DIRECTORY_MODE {
            return Err(BindError::DirectoryNotPrivate { mode });
        }
        Ok(())
    }

    /// Takes the exclusive daemon lock, or reports that another daemon
    /// holds it. A link, directory or other non-file at the lock file's
    /// place is refused as the lock path taken, though only the
    /// user can enter the directory to make one.
    fn take_daemon_lock(directory: &Path) -> Result<std::fs::File, BindError> {
        let lock_path = directory.join(LOCK_FILE_NAME);
        if std::fs::symlink_metadata(&lock_path)
            .is_ok_and(|metadata| !metadata.file_type().is_file())
        {
            return Err(BindError::LockPathTaken);
        }
        let lock_file = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .mode(SOCKET_MODE)
            .open(&lock_path)
            .map_err(BindError::Io)?;
        match lock_file.try_lock() {
            Ok(()) => Ok(lock_file),
            Err(std::fs::TryLockError::WouldBlock) => Err(BindError::DaemonAlreadyListening),
            Err(std::fs::TryLockError::Error(lock_error)) => Err(BindError::Io(lock_error)),
        }
    }

    /// Removes a socket left by a daemon that is gone. Called only with the
    /// daemon lock held, so no other daemon is listening on it: any socket
    /// there is stale. Anything that is not the user's socket is left alone.
    fn remove_stale_socket(socket_path: &Path, daemon_user: PeerUser) -> Result<(), BindError> {
        let metadata = match std::fs::symlink_metadata(socket_path) {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(error) => return Err(BindError::Io(error)),
        };
        if !metadata.file_type().is_socket() || metadata.uid() != daemon_user.user_id {
            return Err(BindError::SocketPathTaken);
        }
        std::fs::remove_file(socket_path).map_err(BindError::Io)
    }
}

/// The Windows transport: not built. WD15 chooses a named pipe restricted to
/// the user's security identifier, with the client's user read from its
/// process token; the pipe name, its security descriptor and the token check
/// wait for experiment 11 on the author's Windows machine.
#[cfg(windows)]
pub struct WindowsNamedPipeListener {
    never_constructed: std::convert::Infallible,
}

#[cfg(windows)]
impl WindowsNamedPipeListener {
    /// Fails loudly, always, until the named pipe is built.
    ///
    /// # Errors
    ///
    /// Always.
    pub fn bind(endpoint: &DaemonEndpoint, daemon_user: PeerUser) -> Result<Self, BindError> {
        let _ = (endpoint, daemon_user);
        Err(BindError::TransportUnavailable(
            TransportUnavailable::WindowsNamedPipeAwaitsExperiment11,
        ))
    }
}

#[cfg(windows)]
impl ConnectionListener for WindowsNamedPipeListener {
    type Stream = tokio::io::DuplexStream;

    async fn accept(&mut self) -> std::io::Result<AcceptedConnection<Self::Stream>> {
        match self.never_constructed {}
    }
}

#[cfg(all(test, windows))]
mod tests {
    use std::path::PathBuf;

    use tfii_client::DaemonEndpoint;
    use tfii_client::transport::TransportUnavailable;

    use super::{BindError, WindowsNamedPipeListener};
    use crate::peer::PeerUser;

    #[test]
    fn binding_on_windows_fails_loudly_naming_experiment_11() {
        let endpoint =
            DaemonEndpoint::at_socket_path(PathBuf::from("C:\\tfii\\tfiid")).expect("short");
        assert!(matches!(
            WindowsNamedPipeListener::bind(&endpoint, PeerUser { user_id: 0 }),
            Err(BindError::TransportUnavailable(
                TransportUnavailable::WindowsNamedPipeAwaitsExperiment11
            ))
        ));
    }
}
