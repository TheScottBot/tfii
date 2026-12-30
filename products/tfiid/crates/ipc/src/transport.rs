//! The daemon's side of the transport, behind one interface (section 11), so
//! everything above it is the same on every platform. macOS listens on a Unix
//! domain socket; Windows on the per user, per session named pipe of WD15
//! (TRANSPORT.md, sections 1 and 2, Windows). What a Windows pipe's client
//! and a held name mean is decided here, in code that runs on any platform;
//! only the Win32 calls are Windows only.

use std::future::Future;

use tfii_client::connection::CallError;
use tfii_client::named_pipe::{
    OpenFailure, first_instance_name_held, open_failure, other_end_gone,
};
use tfii_client::transport::{ConnectError, TransportStream};
use tfii_client::{ClientError, ConsumerClient};
use tfii_protocol::generated::ClientName;

pub use crate::peer::PeerCredentials;
use crate::peer::{PeerUser, UserId};
use crate::provider_program::PeerProgram;

/// One accepted connection and the user the kernel says is at its other end.
pub struct AcceptedConnection<Stream> {
    pub stream: Stream,
    /// The peer's user, or why it is not known; the peer check refuses
    /// every peer that is not the daemon's own user.
    pub peer: PeerCredentials,
    /// The peer's process id, where the transport reads one: on Windows the
    /// pipe client's, from `GetNamedPipeClientProcessId` at accept, for a
    /// session's optional process id in the providers result, so a
    /// consumer can lend the foreground to the Thing's own provider alone
    /// (WD23, revision 28); `None` on macOS, where the process id is never
    /// used because it can be reused, and on Windows when the read failed. Who
    /// may connect is never decided by it: on Windows it only reaches the
    /// client's token, as TRANSPORT.md, section 2, says.
    pub peer_process_id: Option<u32>,
    /// What tells the peer's program from another, read at accept, for the
    /// check of a provider ([`crate::provider_program`]); `None` where the
    /// transport reads nothing, or the peer had already gone.
    pub peer_program: Option<PeerProgram>,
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
    /// Something other than the user's socket is at the socket path, or at
    /// the name the socket is made under. Never deleted.
    SocketPathTaken,
    /// Something other than a plain file, such as a link or a directory, is
    /// at the daemon lock's path. Never followed or deleted.
    LockPathTaken,
    /// Another daemon holds the daemon lock beside the socket; on Windows,
    /// a daemon of the user holds the pipe's name and answered a hello.
    DaemonAlreadyListening,
    /// Windows only: the pipe's name is held by a process that is not a
    /// daemon of the user, possibly another user's, squatting on the name to
    /// keep tfii out. The daemon stops, and never takes the name over.
    PipeNameTaken,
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
                    "something other than the user's own socket is at tfiid.sock, or at tfiid.new, \
                     the name it is made under"
                )
            }
            Self::DaemonAlreadyListening => {
                write!(formatter, "another daemon of this user is listening")
            }
            Self::PipeNameTaken => write!(
                formatter,
                "the pipe's name is held by a process that is not a tfii daemon of this user; \
                 it may be another user's, keeping tfii out"
            ),
            Self::Io(io_error) => write!(formatter, "{io_error}"),
        }
    }
}

impl std::error::Error for BindError {}

/// What a Windows pipe says of its client (TRANSPORT.md, section 2): the
/// client's process id, then the user in that process's token. A client
/// gone before its process id was read is counted apart; one whose process
/// or token cannot be read is unknown, and refused. The process id is kept
/// alongside, for [`AcceptedConnection::peer_process_id`]; it is `None`
/// only when the read failed.
pub fn pipe_client_credentials(
    process_id: std::io::Result<u32>,
    user_of: impl FnOnce(u32) -> std::io::Result<UserId>,
) -> (PeerCredentials, Option<u32>) {
    match process_id {
        Err(read_error) if other_end_gone(&read_error) => {
            (PeerCredentials::ClosedBeforeCheck, None)
        }
        Err(_) => (PeerCredentials::Unreadable, None),
        Ok(process_id) => {
            let peer = user_of(process_id).map_or(PeerCredentials::Unreadable, |user_id| {
                PeerCredentials::User(PeerUser { user_id })
            });
            (peer, Some(process_id))
        }
    }
}

/// What the daemon learned of the process holding its pipe's name when
/// creating the first instance met `ERROR_ACCESS_DENIED` (TRANSPORT.md,
/// section 1, Windows, step 3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NameHolder {
    /// Its pipe was gone by the time it was reached: the holder ended, as a
    /// daemon does when another starts in its place, so the first instance
    /// is tried again.
    Gone,
    /// It could not be reached as a client, for a reason other than its
    /// pipe being gone.
    Unreachable,
    /// The client's check of the server's user refused it: another user's
    /// process, or one whose user could not be read. No hello was sent.
    AnotherUser,
    /// A process of the user that answered the hello as a daemon does, with
    /// its welcome or a refusal.
    DaemonOfTheUser,
    /// A process of the user that did not answer the hello as a daemon.
    NotADaemon,
}

impl NameHolder {
    /// Why the daemon stops: only a daemon of the user is already listening;
    /// anything else holding the name has taken it.
    #[must_use]
    pub const fn bind_error(self) -> BindError {
        match self {
            Self::DaemonOfTheUser => BindError::DaemonAlreadyListening,
            Self::Gone | Self::Unreachable | Self::AnotherUser | Self::NotADaemon => {
                BindError::PipeNameTaken
            }
        }
    }

    /// Classifies a connect to the holder and, after one of the user's, the
    /// hello sent there.
    #[must_use]
    pub fn from_probe(connected: Result<(), &ConnectError>, hello: Option<&ClientError>) -> Self {
        match (connected, hello) {
            (Err(ConnectError::ServerUserMismatch(_)), _) => Self::AnotherUser,
            (Err(ConnectError::Io(io_error)), _)
                if open_failure(io_error) == OpenFailure::Missing =>
            {
                Self::Gone
            }
            (Err(ConnectError::Io(_)), _) => Self::Unreachable,
            (Ok(()), None | Some(ClientError::Hello(CallError::Refused { .. }))) => {
                Self::DaemonOfTheUser
            }
            (Ok(()), Some(_)) => Self::NotADaemon,
        }
    }
}

/// The client name the daemon gives itself when it says hello to the holder
/// of its pipe's name.
pub const NAME_HOLDER_PROBE_CLIENT: &str = "tfiid-name-holder-probe";

/// Says hello as a consumer to the holder of the pipe's name, over a
/// connect already checked to reach a process of the user, and says what
/// the holder is. A holder that never answers is given up on after the
/// client library's call timeout.
pub async fn probe_name_holder<Stream: TransportStream>(
    connected: Result<Stream, ConnectError>,
) -> NameHolder {
    let stream = match connected {
        Ok(stream) => stream,
        Err(connect_error) => return NameHolder::from_probe(Err(&connect_error), None),
    };
    let client_name = ClientName::try_from(NAME_HOLDER_PROBE_CLIENT)
        .unwrap_or_else(|_| unreachable!("a short, valid client name"));
    match ConsumerClient::over_stream(stream, client_name).await {
        Ok(client) => {
            client.close().await;
            NameHolder::from_probe(Ok(()), None)
        }
        Err(hello_error) => NameHolder::from_probe(Ok(()), Some(&hello_error)),
    }
}

/// How many times the daemon creates its pipe's first instance when each
/// time the name is held and its holder is gone before it is reached: a
/// daemon ending as another starts frees the name at once, so a second try
/// finds it free, and the bound only keeps a name that flickers from
/// holding the daemon in a loop.
pub const FIRST_INSTANCE_ATTEMPTS: u32 = 3;

/// Creates the pipe's first instance with `create`, and when the name is
/// already held (`ERROR_ACCESS_DENIED`), says why with `probe_holder`: a
/// daemon of the user, or anything else that holds it, stops the daemon,
/// and a holder gone by the time it was reached is followed by another try,
/// up to [`FIRST_INSTANCE_ATTEMPTS`] (TRANSPORT.md, section 1, Windows,
/// step 3).
///
/// # Errors
///
/// As [`NameHolder::bind_error`] for a held name, and [`BindError::Io`] for
/// any other failure to create the instance.
pub async fn claim_pipe_name<Instance, Create, Probe, ProbeFuture>(
    mut create: Create,
    mut probe_holder: Probe,
) -> Result<Instance, BindError>
where
    Create: FnMut() -> std::io::Result<Instance>,
    Probe: FnMut() -> ProbeFuture,
    ProbeFuture: Future<Output = NameHolder>,
{
    let mut attempts = 0_u32;
    loop {
        attempts += 1;
        match create() {
            Ok(instance) => return Ok(instance),
            Err(create_error) if first_instance_name_held(&create_error) => {
                let holder = probe_holder().await;
                if holder != NameHolder::Gone || attempts >= FIRST_INSTANCE_ATTEMPTS {
                    return Err(holder.bind_error());
                }
            }
            Err(create_error) => return Err(BindError::Io(create_error)),
        }
    }
}

#[cfg(unix)]
pub use unix_socket::UnixSocketListener;

#[cfg(unix)]
mod unix_socket {
    use std::os::unix::fs::{
        DirBuilderExt, FileTypeExt, MetadataExt, OpenOptionsExt, PermissionsExt,
    };
    use std::path::{Path, PathBuf};

    use tfii_client::DaemonEndpoint;
    use tfii_client::endpoint::SOCKET_FILE_NAME;
    use tokio::net::{UnixListener, UnixStream};

    use super::{AcceptedConnection, BindError, ConnectionListener};
    use crate::peer::{PeerUser, PeerUserCheck};
    use crate::provider_program::PeerProgram;

    /// Only the user may enter the directory, and only the user may read and
    /// write the socket (section 11).
    const DIRECTORY_MODE: u32 = 0o700;
    const SOCKET_MODE: u32 = 0o600;

    /// The lock file beside the socket. The daemon holding an exclusive lock
    /// on it is the only one that may replace or bind the socket, and it
    /// holds the lock for its lifetime; the kernel releases it when the
    /// process ends, however it ends.
    pub const LOCK_FILE_NAME: &str = "tfiid.lock";

    /// The name the socket is made under, beside its own, until it is
    /// listening. One fixed name is enough, since only the daemon holding
    /// the lock uses it.
    pub const NEW_SOCKET_FILE_NAME: &str = "tfiid.new";

    // No longer than the socket's own name, so where that fits, this does.
    const _: () = assert!(NEW_SOCKET_FILE_NAME.len() <= SOCKET_FILE_NAME.len());

    /// The daemon's Unix domain socket.
    pub struct UnixSocketListener {
        listener: UnixListener,
        socket_path: PathBuf,
        /// Held, never read: dropping it releases the lock.
        _daemon_lock: std::fs::File,
    }

    impl UnixSocketListener {
        /// Prepares the directory, takes the lock, makes the socket under
        /// [`NEW_SOCKET_FILE_NAME`] and, once it is listening and
        /// restricted, gives it its own name in one step, in place of any
        /// stale socket. So the socket's own name, once it appears or
        /// changes, is a daemon that accepts connections.
        ///
        /// # Errors
        ///
        /// As [`BindError`].
        pub fn bind(endpoint: &DaemonEndpoint, daemon_user: PeerUser) -> Result<Self, BindError> {
            prepare_directory(endpoint.socket_directory(), daemon_user)?;
            let daemon_lock = take_daemon_lock(endpoint.socket_directory())?;
            let new_path = endpoint.socket_directory().join(NEW_SOCKET_FILE_NAME);
            // Left by a daemon that was stopped before its rename.
            if is_the_users_socket(&new_path, daemon_user)? {
                std::fs::remove_file(&new_path).map_err(BindError::Io)?;
            }
            // Bound and listening from here.
            let listener = UnixListener::bind(&new_path).map_err(BindError::Io)?;
            if let Err(error) = put_in_place(&new_path, endpoint.socket_path(), daemon_user) {
                let _ = std::fs::remove_file(&new_path);
                return Err(error);
            }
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
            let peer_program = peer_program_of(&stream);
            // The process id is never read here: it can be reused, and
            // only Windows needs one, to lend the foreground (WD23).
            Ok(AcceptedConnection {
                stream,
                peer,
                peer_process_id: None,
                peer_program,
            })
        }
    }

    /// The audit token of the process that last used the other end, which a
    /// peer just accepted connected with.
    #[cfg(target_os = "macos")]
    fn peer_program_of(stream: &UnixStream) -> Option<PeerProgram> {
        use nix::sys::socket::{getsockopt, sockopt::LocalPeerToken};
        getsockopt(stream, LocalPeerToken)
            .ok()
            .map(|token| tfii_program_identity::macos::AuditToken(token.val))
    }

    #[cfg(not(target_os = "macos"))]
    const fn peer_program_of(_stream: &UnixStream) -> Option<PeerProgram> {
        None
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

    /// Restricts the listening socket at `new_path` and renames it to
    /// `socket_path`. Called only with the daemon lock held, so a socket
    /// already there is stale, and the rename replaces it.
    fn put_in_place(
        new_path: &Path,
        socket_path: &Path,
        daemon_user: PeerUser,
    ) -> Result<(), BindError> {
        // Between the bind and this call the socket has the umask's mode,
        // but only the user can enter its directory, so nobody else can
        // reach it in that moment.
        std::fs::set_permissions(new_path, std::fs::Permissions::from_mode(SOCKET_MODE))
            .map_err(BindError::Io)?;
        // Checked last, since a rename would replace a file as readily.
        is_the_users_socket(socket_path, daemon_user)?;
        std::fs::rename(new_path, socket_path).map_err(BindError::Io)
    }

    /// Whether the user's socket is at `socket_path`, or nothing is.
    /// Anything else there is refused, and left alone.
    fn is_the_users_socket(socket_path: &Path, daemon_user: PeerUser) -> Result<bool, BindError> {
        let metadata = match std::fs::symlink_metadata(socket_path) {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(false),
            Err(error) => return Err(BindError::Io(error)),
        };
        if !metadata.file_type().is_socket() || metadata.uid() != daemon_user.user_id {
            return Err(BindError::SocketPathTaken);
        }
        Ok(true)
    }
}

#[cfg(windows)]
pub use named_pipe_listener::NamedPipeListener;

#[cfg(windows)]
mod named_pipe_listener {
    use std::time::Duration;

    use tfii_client::DaemonEndpoint;
    use tfii_client::daemon_wait::{DaemonWait, TransportKind, wait_out_busy_pipe};
    use tfii_client::transport::connect;
    use tokio::net::windows::named_pipe::NamedPipeServer;

    use super::{
        AcceptedConnection, BindError, ConnectionListener, claim_pipe_name,
        pipe_client_credentials, probe_name_holder,
    };
    use crate::peer::PeerUser;
    use crate::win32::{FirstInstance, PipeSecurity, client_process_id, create_instance};

    /// How long the daemon tries to reach the holder of its pipe's name
    /// while every instance of it is busy, before calling the name taken
    /// (TRANSPORT.md, section 1, Windows, step 3). A missing pipe is not
    /// waited for: its holder is gone, and the first instance is tried
    /// again.
    const NAME_HOLDER_WAIT: DaemonWait = DaemonWait {
        first_pause: Duration::from_millis(10),
        longest_pause: Duration::from_millis(100),
        give_up_after: Duration::from_secs(1),
    };

    /// The daemon's named pipe. It always holds one instance waiting for
    /// the next client, so the name is held for the daemon's lifetime and
    /// Windows removes it when the last instance closes, however the
    /// process ends.
    pub struct NamedPipeListener {
        pipe_name: String,
        security: PipeSecurity,
        waiting: NamedPipeServer,
    }

    impl NamedPipeListener {
        /// Creates the first instance under the user's security descriptor,
        /// refusing remote clients. If the name is already held, reaches the
        /// holder as a client to say which failure it is (TRANSPORT.md,
        /// section 1, Windows, steps 2 and 3).
        ///
        /// # Errors
        ///
        /// [`BindError::DaemonAlreadyListening`] when a daemon of the user
        /// holds the name, [`BindError::PipeNameTaken`] when anything else
        /// does, and [`BindError::Io`] for any other failure.
        pub async fn bind(
            endpoint: &DaemonEndpoint,
            daemon_user: PeerUser,
        ) -> Result<Self, BindError> {
            let security = PipeSecurity::for_user(&daemon_user.user_id).map_err(BindError::Io)?;
            let waiting = claim_pipe_name(
                || create_instance(endpoint.pipe_name(), &security, FirstInstance::Yes),
                || async {
                    let connected =
                        wait_out_busy_pipe(&NAME_HOLDER_WAIT, TransportKind::CURRENT, || {
                            connect(endpoint)
                        })
                        .await;
                    probe_name_holder(connected).await
                },
            )
            .await?;
            Ok(Self {
                pipe_name: endpoint.pipe_name().to_owned(),
                security,
                waiting,
            })
        }

        fn next_instance(&self) -> std::io::Result<NamedPipeServer> {
            create_instance(&self.pipe_name, &self.security, FirstInstance::No)
        }
    }

    impl ConnectionListener for NamedPipeListener {
        type Stream = NamedPipeServer;

        async fn accept(&mut self) -> std::io::Result<AcceptedConnection<NamedPipeServer>> {
            if let Err(connect_error) = self.waiting.connect().await {
                // A client that connected and went before it was accepted can
                // leave the instance unusable. A fresh one is made before the
                // old is dropped, so the name is never let go.
                if let Ok(fresh) = self.next_instance() {
                    self.waiting = fresh;
                }
                return Err(connect_error);
            }
            // The next client's instance exists before this one is handed
            // on; if it cannot be made, the connected instance stays waiting
            // and is served by the next accept.
            let next = self.next_instance()?;
            let connected = std::mem::replace(&mut self.waiting, next);
            let (peer, peer_process_id) = pipe_client_credentials(
                client_process_id(&connected),
                tfii_client::win32::process_user,
            );
            Ok(AcceptedConnection {
                stream: connected,
                peer,
                peer_process_id,
                // T80 reads what tells one program from another here.
                peer_program: None,
            })
        }
    }
}

#[cfg(test)]
mod tests {

    use tfii_client::ClientError;
    use tfii_client::connection::CallError;
    use tfii_client::framing::{BoundedLineReader, LineRead};
    use tfii_client::named_pipe::ServerUserMismatch;
    use tfii_client::transport::ConnectError;
    use tfii_protocol::generated::{PROTOCOL_VERSION, RefusalReason};
    use tokio::io::AsyncWriteExt;

    use super::{
        BindError, FIRST_INSTANCE_ATTEMPTS, NameHolder, PeerCredentials, claim_pipe_name,
        pipe_client_credentials, probe_name_holder,
    };
    use crate::peer::{PeerUser, UserId};

    /// A user for the portable tests: any value of this platform's kind.
    #[cfg(unix)]
    fn a_user() -> UserId {
        501
    }
    #[cfg(windows)]
    fn a_user() -> UserId {
        tfii_client::named_pipe::SecurityIdentifier::from_bytes(&[
            1, 1, 0, 0, 0, 0, 0, 5, 18, 0, 0, 0,
        ])
        .expect("S-1-5-18")
    }

    fn mismatch() -> ConnectError {
        ConnectError::ServerUserMismatch(ServerUserMismatch::AnotherUser)
    }

    fn refused() -> ClientError {
        ClientError::Hello(CallError::Refused {
            code: -32_000,
            reason: Some(RefusalReason::UnsupportedVersion),
            message: "protocol major 0 is not supported".to_owned(),
        })
    }

    #[test]
    fn a_pipe_client_is_its_process_tokens_user_with_its_process_id_kept() {
        let user = a_user();
        assert_eq!(
            pipe_client_credentials(Ok(4242), |process_id| {
                assert_eq!(process_id, 4242);
                Ok(user)
            }),
            (
                PeerCredentials::User(PeerUser { user_id: user }),
                Some(4242)
            )
        );
    }

    #[test]
    fn a_pipe_client_whose_process_or_token_cannot_be_read_is_unknown() {
        assert_eq!(
            pipe_client_credentials(Ok(4242), |_| Err(std::io::Error::from_raw_os_error(5))),
            (PeerCredentials::Unreadable, Some(4242))
        );
        assert_eq!(
            pipe_client_credentials(Err(std::io::Error::from_raw_os_error(6)), |_| {
                unreachable!("no process to read")
            }),
            (PeerCredentials::Unreadable, None)
        );
    }

    #[test]
    fn a_pipe_client_gone_before_its_process_id_was_read_is_counted_apart() {
        for gone in [109, 232, 233] {
            assert_eq!(
                pipe_client_credentials(Err(std::io::Error::from_raw_os_error(gone)), |_| {
                    unreachable!("no process to read")
                }),
                (PeerCredentials::ClosedBeforeCheck, None),
                "{gone}"
            );
        }
    }

    #[test]
    fn only_a_daemon_of_the_user_holding_the_name_is_already_listening() {
        assert!(matches!(
            NameHolder::DaemonOfTheUser.bind_error(),
            BindError::DaemonAlreadyListening
        ));
        for taken in [
            NameHolder::Unreachable,
            NameHolder::AnotherUser,
            NameHolder::NotADaemon,
        ] {
            assert!(
                matches!(taken.bind_error(), BindError::PipeNameTaken),
                "{taken:?}"
            );
        }
    }

    #[test]
    fn the_holder_is_classified_by_the_connect_and_the_hello() {
        assert_eq!(
            NameHolder::from_probe(Err(&mismatch()), None),
            NameHolder::AnotherUser
        );
        assert_eq!(
            NameHolder::from_probe(
                Err(&ConnectError::ServerUserMismatch(
                    ServerUserMismatch::Unreadable
                )),
                None
            ),
            NameHolder::AnotherUser
        );
        assert_eq!(
            NameHolder::from_probe(
                Err(&ConnectError::Io(std::io::Error::from_raw_os_error(231))),
                None
            ),
            NameHolder::Unreachable
        );
        assert_eq!(
            NameHolder::from_probe(Ok(()), None),
            NameHolder::DaemonOfTheUser
        );
        assert_eq!(
            NameHolder::from_probe(Ok(()), Some(&refused())),
            NameHolder::DaemonOfTheUser
        );
        for not_a_daemon in [
            ClientError::Hello(CallError::TimedOut),
            ClientError::Hello(CallError::ConnectionEnded),
            ClientError::Hello(CallError::UnexpectedResult),
            ClientError::WrongGrant,
        ] {
            assert_eq!(
                NameHolder::from_probe(Ok(()), Some(&not_a_daemon)),
                NameHolder::NotADaemon,
                "{not_a_daemon:?}"
            );
        }
    }

    #[tokio::test]
    async fn another_users_holder_is_sent_nothing() {
        // The connect failed the server user check, so there is no stream to
        // write to: the probe has nothing to say hello over.
        assert_eq!(
            probe_name_holder::<tokio::io::DuplexStream>(Err(mismatch())).await,
            NameHolder::AnotherUser
        );
    }

    #[tokio::test(start_paused = true)]
    async fn a_holder_of_the_user_that_reads_the_hello_and_never_answers_is_not_a_daemon() {
        let (probe_end, mut holder_end) = tokio::io::duplex(4096);
        let holder = tokio::spawn(async move {
            let mut reader = BoundedLineReader::new(&mut holder_end);
            let hello = reader.read_line().await;
            // Held open, silent, until the probe gives up.
            std::future::pending::<()>().await;
            hello.map(|line| matches!(line, LineRead::Line(_)))
        });
        assert_eq!(
            probe_name_holder(Ok(probe_end)).await,
            NameHolder::NotADaemon
        );
        holder.abort();
    }

    /// A holder that reads the probe's hello and answers it with `answer`,
    /// given the hello's id.
    async fn holder_answering(answer: fn(&serde_json::Value) -> serde_json::Value) -> NameHolder {
        let (probe_end, mut holder_end) = tokio::io::duplex(4096);
        let holder = tokio::spawn(async move {
            let (read_half, mut write_half) = tokio::io::split(&mut holder_end);
            let mut reader = BoundedLineReader::new(read_half);
            let Ok(LineRead::Line(hello)) = reader.read_line().await else {
                return;
            };
            let request: serde_json::Value = serde_json::from_slice(&hello).expect("JSON");
            let mut line = answer(&request["id"]).to_string().into_bytes();
            line.push(b'\n');
            write_half.write_all(&line).await.expect("written");
            // Held open while the probe closes its end.
            let _ = reader.read_line().await;
        });
        let found = probe_name_holder(Ok(probe_end)).await;
        holder.await.expect("the holder answered");
        found
    }

    #[tokio::test]
    async fn a_holder_that_answers_the_hello_with_a_refusal_is_a_daemon() {
        let found = holder_answering(|id| {
            serde_json::json!({
                "jsonrpc": "2.0",
                "id": id,
                "error": {
                    "code": -32_000,
                    "message": "protocol major 0 is not supported",
                    "data": {"reason": "unsupported_version"}
                }
            })
        })
        .await;
        assert_eq!(found, NameHolder::DaemonOfTheUser);
    }

    #[tokio::test]
    async fn a_holder_that_welcomes_the_hello_is_a_daemon() {
        let found = holder_answering(|id| {
            serde_json::json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": {
                    "method": "hello",
                    "protocol": PROTOCOL_VERSION,
                    "session": {"role": "consumer"},
                    "operations": ["things.list"],
                    "filter_fields": [],
                    "kinds": []
                }
            })
        })
        .await;
        assert_eq!(found, NameHolder::DaemonOfTheUser);
    }

    #[test]
    fn a_holder_whose_pipe_is_gone_is_told_apart_from_one_unreachable() {
        let missing = ConnectError::Io(std::io::Error::from_raw_os_error(2));
        assert_eq!(
            NameHolder::from_probe(Err(&missing), None),
            NameHolder::Gone
        );
        assert!(matches!(
            NameHolder::Gone.bind_error(),
            BindError::PipeNameTaken
        ));
    }

    /// Runs the claim over scripted creates, one per attempt (`true`
    /// creates, `false` finds the name held), with the holder found as
    /// `holder` each time; says how it ended and how many creates it made.
    async fn claim_through(creates: &[bool], holder: NameHolder) -> (Result<(), BindError>, usize) {
        let mut script = creates.iter().copied();
        let mut made = 0_usize;
        let claimed = claim_pipe_name(
            || {
                made += 1;
                if script.next().unwrap_or(false) {
                    Ok(())
                } else {
                    Err(std::io::Error::from_raw_os_error(5))
                }
            },
            || std::future::ready(holder),
        )
        .await;
        (claimed, made)
    }

    #[tokio::test]
    async fn a_holder_gone_before_it_was_reached_is_followed_by_another_try() {
        let (claimed, made) = claim_through(&[false, true], NameHolder::Gone).await;
        assert!(claimed.is_ok(), "{claimed:?}");
        assert_eq!(made, 2);
    }

    #[tokio::test]
    async fn a_name_that_keeps_flickering_is_given_up_on_at_the_bound() {
        let (claimed, made) = claim_through(&[], NameHolder::Gone).await;
        assert!(
            matches!(claimed, Err(BindError::PipeNameTaken)),
            "{claimed:?}"
        );
        assert_eq!(
            made,
            usize::try_from(FIRST_INSTANCE_ATTEMPTS).expect("small")
        );
    }

    #[tokio::test]
    async fn a_held_name_with_a_holder_still_there_stops_the_daemon_at_once() {
        for (holder, stops_as_listening) in [
            (NameHolder::DaemonOfTheUser, true),
            (NameHolder::AnotherUser, false),
            (NameHolder::NotADaemon, false),
            (NameHolder::Unreachable, false),
        ] {
            let (claimed, made) = claim_through(&[false, true], holder).await;
            assert_eq!(made, 1, "{holder:?}");
            assert_eq!(
                matches!(claimed, Err(BindError::DaemonAlreadyListening)),
                stops_as_listening,
                "{holder:?}"
            );
            assert!(claimed.is_err(), "{holder:?}");
        }
    }

    #[tokio::test]
    async fn any_other_failure_to_create_the_first_instance_is_an_operating_system_error() {
        let claimed: Result<(), BindError> = claim_pipe_name(
            || Err(std::io::Error::from_raw_os_error(231)),
            || async { unreachable!("no holder to probe") },
        )
        .await;
        assert!(matches!(claimed, Err(BindError::Io(_))), "{claimed:?}");
    }
}
