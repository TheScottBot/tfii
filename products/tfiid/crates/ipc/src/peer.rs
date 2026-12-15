//! The peer user check (section 11): every accepted connection's user is
//! compared with the daemon's own, and a mismatch is refused. Same user is
//! the boundary WD6 settles on; code signature checks are later hardening.

/// How a user is known: its effective user id on Unix.
#[cfg(unix)]
pub type UserId = u32;
/// How a user is known: its security identifier on Windows, read from a
/// process token.
#[cfg(windows)]
pub type UserId = tfii_client::named_pipe::SecurityIdentifier;

/// A connecting process's user. On macOS it is the effective user id the
/// kernel captured when the peer connected, and the process id is never
/// used, because it can be reused by another process. On Windows it is the
/// security identifier of the user in the client process's token, reached
/// through the process id while the connection is open (TRANSPORT.md,
/// section 2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PeerUser {
    pub user_id: UserId,
}

/// What the kernel said about a connecting peer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PeerCredentials {
    User(PeerUser),
    /// The credentials could not be read, for a reason other than the peer
    /// having gone.
    Unreadable,
    /// The peer closed its end before its credentials were read.
    ClosedBeforeCheck,
}

/// A peer of another user, one whose user could not be read, or one already
/// gone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PeerRefusal {
    AnotherUser,
    UserUnknown,
    ClosedBeforeCheck,
}

/// Compares peers with the daemon's own user.
#[derive(Debug, Clone, Copy)]
pub struct PeerUserCheck {
    daemon_user: PeerUser,
}

impl PeerUserCheck {
    #[must_use]
    pub const fn new(daemon_user: PeerUser) -> Self {
        Self { daemon_user }
    }

    /// # Errors
    ///
    /// When the peer is another user, or its user is unknown: an unknown user
    /// cannot be shown to be the daemon's, so it is refused.
    pub fn check(&self, peer: PeerCredentials) -> Result<(), PeerRefusal> {
        match peer {
            PeerCredentials::User(user) if user == self.daemon_user => Ok(()),
            PeerCredentials::User(_) => Err(PeerRefusal::AnotherUser),
            PeerCredentials::Unreadable => Err(PeerRefusal::UserUnknown),
            PeerCredentials::ClosedBeforeCheck => Err(PeerRefusal::ClosedBeforeCheck),
        }
    }

    /// The credentials a credential read gave: a peer already gone is told
    /// apart from one whose credentials could not be read.
    #[must_use]
    pub fn credentials_from(read: std::io::Result<UserId>) -> PeerCredentials {
        match read {
            Ok(user_id) => PeerCredentials::User(PeerUser { user_id }),
            Err(read_error)
                if matches!(
                    read_error.kind(),
                    std::io::ErrorKind::NotConnected
                        | std::io::ErrorKind::ConnectionReset
                        | std::io::ErrorKind::BrokenPipe
                ) =>
            {
                PeerCredentials::ClosedBeforeCheck
            }
            Err(_) => PeerCredentials::Unreadable,
        }
    }
}

/// The daemon's own user, as the kernel reports it on a socket.
///
/// It is read from a connected socket pair, so it is exactly the value a
/// peer's credentials will be compared with: the effective user id that
/// `getpeereid` reports, through the same safe call. This needs no `unsafe`
/// and no further dependency (Plan record, section 7, runtime and socket).
///
/// # Errors
///
/// When the socket pair cannot be made, or its credentials read. Must be
/// called inside the runtime.
#[cfg(unix)]
pub fn current_user() -> std::io::Result<PeerUser> {
    let (one_end, _other_end) = tokio::net::UnixStream::pair()?;
    Ok(PeerUser {
        user_id: one_end.peer_cred()?.uid(),
    })
}

/// The daemon's own user, from its process token: the value a client's
/// token user is compared with (TRANSPORT.md, section 1, Windows, step 1).
///
/// # Errors
///
/// When the token or its user cannot be read.
#[cfg(windows)]
pub fn current_user() -> std::io::Result<PeerUser> {
    Ok(PeerUser {
        user_id: tfii_client::win32::current_process_user()?,
    })
}

#[cfg(all(test, unix))]
mod tests {
    use super::{PeerCredentials, PeerRefusal, PeerUser, PeerUserCheck};

    #[test]
    fn a_peer_gone_before_its_check_is_told_apart_from_unreadable_credentials() {
        let check = PeerUserCheck::new(PeerUser { user_id: 501 });
        assert_eq!(
            check.check(PeerCredentials::ClosedBeforeCheck),
            Err(PeerRefusal::ClosedBeforeCheck)
        );
        assert_eq!(
            PeerUserCheck::credentials_from(Err(std::io::ErrorKind::NotConnected.into())),
            PeerCredentials::ClosedBeforeCheck
        );
        assert_eq!(
            PeerUserCheck::credentials_from(Err(std::io::ErrorKind::PermissionDenied.into())),
            PeerCredentials::Unreadable
        );
        assert_eq!(
            PeerUserCheck::credentials_from(Ok(501)),
            PeerCredentials::User(PeerUser { user_id: 501 })
        );
    }

    #[test]
    fn a_peer_of_the_daemons_own_user_passes() {
        let check = PeerUserCheck::new(PeerUser { user_id: 501 });
        assert_eq!(
            check.check(PeerCredentials::User(PeerUser { user_id: 501 })),
            Ok(())
        );
    }

    #[test]
    fn a_peer_of_another_user_is_refused() {
        let check = PeerUserCheck::new(PeerUser { user_id: 501 });
        assert_eq!(
            check.check(PeerCredentials::User(PeerUser { user_id: 502 })),
            Err(PeerRefusal::AnotherUser)
        );
        assert_eq!(
            check.check(PeerCredentials::User(PeerUser { user_id: 0 })),
            Err(PeerRefusal::AnotherUser)
        );
    }

    #[test]
    fn a_peer_whose_user_is_unknown_is_refused() {
        let check = PeerUserCheck::new(PeerUser { user_id: 501 });
        assert_eq!(
            check.check(PeerCredentials::Unreadable),
            Err(PeerRefusal::UserUnknown)
        );
    }

    #[tokio::test]
    async fn the_daemons_own_user_is_read_from_the_kernel() {
        let user = super::current_user().expect("a socket pair");
        let home_owner = std::os::unix::fs::MetadataExt::uid(
            &std::fs::metadata(std::env::temp_dir()).expect("exists"),
        );
        // The temporary directory is the user's own on macOS; elsewhere it
        // may be shared, so only a match is checked where it is owned.
        if home_owner != 0 {
            assert_eq!(user.user_id, home_owner);
        }
    }
}
