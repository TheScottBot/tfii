//! The transport behind one interface (section 11): a byte stream to the
//! daemon. Everything above it, the framing, the envelopes and the sessions,
//! is the same on every platform. macOS uses a Unix domain socket; Windows
//! will use the named pipe WD15 settles once experiment 11 has run on the
//! author's Windows machine.

use tokio::io::{AsyncRead, AsyncWrite};

use crate::endpoint::DaemonEndpoint;

/// A connected byte stream to or from the daemon, whatever carries it.
pub trait TransportStream: AsyncRead + AsyncWrite + Send + Unpin + 'static {}

impl<Stream> TransportStream for Stream where Stream: AsyncRead + AsyncWrite + Send + Unpin + 'static
{}

/// A platform whose transport is not built. Returned loudly, never replaced
/// by a fallback, because a fallback transport would not carry the guarantee
/// section 11 asks for: only the user's own processes can connect.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransportUnavailable {
    /// WD15 chooses a named pipe restricted to the user's security
    /// identifier, with the client's user read from its process token. The
    /// pipe name, its security descriptor and the token check wait for
    /// experiment 11 on the author's Windows machine (Appendix A).
    WindowsNamedPipeAwaitsExperiment11,
}

impl std::fmt::Display for TransportUnavailable {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::WindowsNamedPipeAwaitsExperiment11 => write!(
                formatter,
                "the Windows named pipe transport (WD15) is not built: it waits for experiment 11"
            ),
        }
    }
}

impl std::error::Error for TransportUnavailable {}

/// Why a connection could not be made.
#[derive(Debug)]
pub enum ConnectError {
    TransportUnavailable(TransportUnavailable),
    Io(std::io::Error),
}

impl std::fmt::Display for ConnectError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::TransportUnavailable(unavailable) => write!(formatter, "{unavailable}"),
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
pub async fn connect(endpoint: &DaemonEndpoint) -> Result<impl TransportStream, ConnectError> {
    tokio::net::UnixStream::connect(endpoint.socket_path())
        .await
        .map_err(ConnectError::Io)
}

/// Fails loudly: the Windows transport waits for experiment 11 (WD15).
///
/// # Errors
///
/// Always, until the named pipe is built.
#[cfg(windows)]
pub async fn connect(endpoint: &DaemonEndpoint) -> Result<tokio::io::DuplexStream, ConnectError> {
    let _ = endpoint;
    Err(ConnectError::TransportUnavailable(
        TransportUnavailable::WindowsNamedPipeAwaitsExperiment11,
    ))
}

#[cfg(all(test, windows))]
mod tests {
    use std::path::PathBuf;

    use super::{ConnectError, TransportUnavailable, connect};
    use crate::endpoint::DaemonEndpoint;

    #[tokio::test]
    async fn connecting_on_windows_fails_loudly_naming_experiment_11() {
        let endpoint =
            DaemonEndpoint::at_socket_path(PathBuf::from("C:\\tfii\\tfiid")).expect("short");
        assert!(matches!(
            connect(&endpoint).await,
            Err(ConnectError::TransportUnavailable(
                TransportUnavailable::WindowsNamedPipeAwaitsExperiment11
            ))
        ));
    }
}
