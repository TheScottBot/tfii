//! The transport behind one interface (section 11): a byte stream to the
//! daemon. Everything above it, the framing, the envelopes and the sessions,
//! is the same on every platform. macOS uses a Unix domain socket; Windows
//! uses the per user, per session named pipe of WD15 (TRANSPORT.md, section
//! 1), opened at the identification level and checked to be held by the
//! client's own user before anything is written.

use tokio::io::{AsyncRead, AsyncWrite};

use crate::endpoint::DaemonEndpoint;
use crate::named_pipe::ServerUserMismatch;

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

/// Connects to the daemon's Unix domain socket.
///
/// # Errors
///
/// When nothing is listening, or the socket cannot be reached.
#[cfg(unix)]
pub async fn connect(
    endpoint: &DaemonEndpoint,
) -> Result<impl TransportStream + use<>, ConnectError> {
    tokio::net::UnixStream::connect(endpoint.socket_path())
        .await
        .map_err(ConnectError::Io)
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
