//! The transport behind one interface (section 11): a byte stream to the
//! daemon. Everything above it, the framing, the envelopes and the sessions,
//! is the same on every platform. macOS uses a Unix domain socket; Windows
//! uses the per user, per session named pipe of WD15 (TRANSPORT.md, section
//! 1), opened at the identification level and checked to be held by the
//! client's own user before anything is written.

use tokio::io::{AsyncRead, AsyncWrite};

use crate::endpoint::DaemonEndpoint;
use crate::named_pipe::ServerUserMismatch;
#[cfg(unix)]
use crate::named_pipe::check_server_user;

/// A connected byte stream to or from the daemon, whatever carries it.
pub trait TransportStream: AsyncRead + AsyncWrite + Send + Unpin + 'static {}

impl<Stream> TransportStream for Stream where Stream: AsyncRead + AsyncWrite + Send + Unpin + 'static
{}

/// The category of a Windows client's refusal of a pipe held by a process
/// that is not its own user's (TRANSPORT.md, section 1, Windows, step 3).
pub const SERVER_USER_MISMATCH: &str = "server_user_mismatch";

/// Why a connection could not be made.
#[derive(Debug)]
pub enum ConnectError {
    /// On Windows, the pipe is held by a process that is not the client's
    /// own user's, or whose user could not be read. Nothing was written, and
    /// waiting will not mend it.
    ServerUserMismatch(ServerUserMismatch),
    Io(std::io::Error),
}

impl ConnectError {
    /// The failure's category, for a structured line: `server_user_mismatch`
    /// for the Windows check of the server's user (TRANSPORT.md, section 1),
    /// and otherwise `connect_failed`.
    #[must_use]
    pub const fn category(&self) -> &'static str {
        match self {
            Self::ServerUserMismatch(_) => SERVER_USER_MISMATCH,
            Self::Io(_) => "connect_failed",
        }
    }
}

impl std::fmt::Display for ConnectError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::ServerUserMismatch(mismatch) => {
                write!(formatter, "refused the daemon's pipe: {mismatch}")
            }
            Self::Io(io_error) => write!(formatter, "could not connect: {io_error}"),
        }
    }
}

impl std::error::Error for ConnectError {}

/// Connects to the daemon's Unix domain socket and, before anything is
/// written, checks the process listening on it runs as the client's own user
/// (TRANSPORT.md, section 2).
///
/// # Errors
///
/// When nothing is listening, the socket cannot be reached, or it is another
/// user's ([`ConnectError::ServerUserMismatch`]).
#[cfg(unix)]
pub async fn connect(
    endpoint: &DaemonEndpoint,
) -> Result<impl TransportStream + use<>, ConnectError> {
    let stream = tokio::net::UnixStream::connect(endpoint.socket_path())
        .await
        .map_err(ConnectError::Io)?;
    let listening_user = stream.peer_cred().map(|credentials| credentials.uid());
    check_listening_user(current_user_id(), listening_user)
        .map_err(ConnectError::ServerUserMismatch)?;
    Ok(stream)
}

/// A daemon that has already closed the connection has no user to read, and
/// nothing sent can reach anybody, so the hello finds the connection ended.
#[cfg(unix)]
fn check_listening_user(
    own_user: std::io::Result<u32>,
    listening_user: std::io::Result<u32>,
) -> Result<(), ServerUserMismatch> {
    if listening_user.as_ref().is_err_and(is_peer_gone) {
        return Ok(());
    }
    check_server_user(own_user, listening_user)
}

/// Whether reading a peer's user failed since the peer has gone.
#[must_use]
pub fn is_peer_gone(read_error: &std::io::Error) -> bool {
    matches!(
        read_error.kind(),
        std::io::ErrorKind::NotConnected
            | std::io::ErrorKind::ConnectionReset
            | std::io::ErrorKind::BrokenPipe
    )
}

/// This process's user, as the kernel reports it on a socket.
///
/// It is read from a connected socket pair, so it is exactly the value a
/// peer's credentials are compared with: the effective user id that
/// `getpeereid` reports, through the same safe call. This needs no `unsafe`
/// and no further dependency (Plan record, section 7, runtime and socket).
///
/// # Errors
///
/// When the socket pair cannot be made, or its credentials read. Must be
/// called inside the runtime.
#[cfg(unix)]
pub fn current_user_id() -> std::io::Result<u32> {
    let (one_end, _other_end) = tokio::net::UnixStream::pair()?;
    Ok(one_end.peer_cred()?.uid())
}

/// Opens the daemon's named pipe at the identification level, then, before
/// anything is written, checks the process holding the instance reached runs
/// as the client's own user (TRANSPORT.md, section 1, Windows).
///
/// # Errors
///
/// When the pipe is missing or busy, cannot be opened, or is held by a
/// process that is not the user's ([`ConnectError::ServerUserMismatch`]).
#[cfg(windows)]
pub async fn connect(
    endpoint: &DaemonEndpoint,
) -> Result<impl TransportStream + use<>, ConnectError> {
    crate::win32::connect_checked(endpoint.pipe_name())
}

#[cfg(test)]
mod tests {
    use super::ConnectError;
    use crate::named_pipe::ServerUserMismatch;

    #[cfg(unix)]
    #[test]
    fn a_socket_of_another_user_is_refused_and_one_already_closed_is_left_to_the_hello() {
        use super::check_listening_user;
        use std::io::ErrorKind;

        assert_eq!(check_listening_user(Ok(501), Ok(501)), Ok(()));
        for other in [502, 0] {
            assert_eq!(
                check_listening_user(Ok(501), Ok(other)),
                Err(ServerUserMismatch::AnotherUser)
            );
        }
        assert_eq!(
            check_listening_user(Ok(501), Err(ErrorKind::PermissionDenied.into())),
            Err(ServerUserMismatch::Unreadable)
        );
        assert_eq!(
            check_listening_user(Err(ErrorKind::OutOfMemory.into()), Ok(501)),
            Err(ServerUserMismatch::Unreadable)
        );
        assert_eq!(
            check_listening_user(Ok(501), Err(ErrorKind::NotConnected.into())),
            Ok(())
        );
    }

    #[test]
    fn a_server_user_mismatch_is_reported_by_its_own_category() {
        assert_eq!(
            ConnectError::ServerUserMismatch(ServerUserMismatch::AnotherUser).category(),
            "server_user_mismatch"
        );
        assert_eq!(
            ConnectError::ServerUserMismatch(ServerUserMismatch::Unreadable).category(),
            "server_user_mismatch"
        );
        assert_eq!(
            ConnectError::Io(std::io::ErrorKind::NotFound.into()).category(),
            "connect_failed"
        );
    }
}
