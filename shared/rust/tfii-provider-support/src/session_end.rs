//! Why a provider's session ended, with the category its session ended line
//! gives (datum 0.15).

use tfii_client::ClientError;
use tfii_client::transport::{ConnectError, SERVER_USER_MISMATCH};

/// Why the session ended. Each provider ends in some of these: only the
/// macOS provider has an engine to stop, and only a Windows client refuses
/// a pipe held by another user, which a Unix socket never gives.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionEnd {
    /// The daemon could not be reached: it was still not listening when the
    /// wait for it gave up, or the connect failed in a way waiting cannot
    /// mend.
    DaemonUnreachable,
    /// The pipe was held by a process that is not the user's, or whose user
    /// could not be read, so nothing was sent (TRANSPORT.md, section 1,
    /// Windows, step 3); its category is the client library's. Windows only.
    ServerUserMismatch,
    /// The daemon refused the hello.
    HelloRefused,
    /// The daemon closed the connection.
    ConnectionEnded,
    /// A message could not be written.
    SendFailed,
    /// The provider's logic stopped. The macOS provider only, whose logic
    /// runs on an engine thread of its own.
    EngineStopped,
    /// The process was asked to stop, and said goodbye.
    Terminated,
}

impl SessionEnd {
    /// The end of a session whose connection never opened: a daemon that
    /// did not answer, or one that refused the hello.
    #[must_use]
    pub const fn not_connected(failure: &ClientError) -> Self {
        match failure {
            ClientError::Connect(ConnectError::ServerUserMismatch(_)) => Self::ServerUserMismatch,
            ClientError::Connect(ConnectError::Io(_)) => Self::DaemonUnreachable,
            ClientError::Hello(_) | ClientError::WrongGrant => Self::HelloRefused,
        }
    }

    /// The category for the session ended line.
    #[must_use]
    pub const fn category(self) -> &'static str {
        match self {
            Self::DaemonUnreachable => "daemon_unreachable",
            Self::ServerUserMismatch => SERVER_USER_MISMATCH,
            Self::HelloRefused => "hello_refused",
            Self::ConnectionEnded => "connection_ended",
            Self::SendFailed => "send_failed",
            Self::EngineStopped => "engine_stopped",
            Self::Terminated => "terminated",
        }
    }
}

#[cfg(test)]
mod tests {
    use tfii_client::ClientError;
    use tfii_client::connection::CallError;
    use tfii_client::named_pipe::ServerUserMismatch;
    use tfii_client::transport::ConnectError;

    use super::SessionEnd;

    #[test]
    fn a_pipe_held_by_another_user_ends_the_session_by_the_clients_own_category() {
        for mismatch in [
            ServerUserMismatch::AnotherUser,
            ServerUserMismatch::Unreadable,
        ] {
            let failure = ConnectError::ServerUserMismatch(mismatch);
            let category = failure.category();
            let ended = SessionEnd::not_connected(&ClientError::Connect(failure));
            assert_eq!(ended, SessionEnd::ServerUserMismatch);
            assert_eq!(ended.category(), category);
            assert_eq!(ended.category(), "server_user_mismatch");
        }
    }

    #[test]
    fn a_daemon_not_reached_and_a_refused_hello_keep_their_categories() {
        let unreachable = SessionEnd::not_connected(&ClientError::Connect(ConnectError::Io(
            std::io::ErrorKind::NotFound.into(),
        )));
        assert_eq!(unreachable.category(), "daemon_unreachable");
        let refused = SessionEnd::not_connected(&ClientError::Hello(CallError::TimedOut));
        assert_eq!(refused.category(), "hello_refused");
        assert_eq!(
            SessionEnd::not_connected(&ClientError::WrongGrant),
            SessionEnd::HelloRefused
        );
    }

    #[test]
    fn every_end_has_its_own_category() {
        let ends = [
            SessionEnd::DaemonUnreachable,
            SessionEnd::ServerUserMismatch,
            SessionEnd::HelloRefused,
            SessionEnd::ConnectionEnded,
            SessionEnd::SendFailed,
            SessionEnd::EngineStopped,
            SessionEnd::Terminated,
        ];
        let categories: Vec<&str> = ends.iter().map(|end| end.category()).collect();
        assert_eq!(
            categories,
            vec![
                "daemon_unreachable",
                "server_user_mismatch",
                "hello_refused",
                "connection_ended",
                "send_failed",
                "engine_stopped",
                "terminated",
            ]
        );
    }
}
