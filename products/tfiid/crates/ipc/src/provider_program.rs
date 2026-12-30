//! Which program a provider is (section 11, WD6). The peer check says only
//! whose process it is, and any program of the user could give a provider's
//! id in its hello. So a daemon signed with a certificate accepts a provider
//! only when macOS says its process runs the program tfii signs for that id,
//! with the daemon's own certificate.
//!
//! A daemon without one, as every development build is, has nothing to
//! compare with and checks the user alone. Its own signature decides that
//! ([`ProviderPrograms`]), never anything a peer says. Consumers are never
//! asked what they are: the command line is open to every program of the
//! user.

use std::sync::Arc;

use tfii_program_identity::ProgramDoubt;
use tfii_protocol::generated::ProviderId;

/// What the transport read of a connected process that tells its program
/// from another: on macOS its audit token, which names the process and the
/// program it ran when it was accepted, so neither a reused process id nor a
/// process that has become another program since passes for it.
#[cfg(target_os = "macos")]
pub type PeerProgram = tfii_program_identity::macos::AuditToken;
/// Nothing is read elsewhere yet; on Windows that is T80's.
#[cfg(not(target_os = "macos"))]
pub type PeerProgram = std::convert::Infallible;

/// Says whether a provider is the program it should be.
pub trait ProviderProgramCheck: Send + Sync + 'static {
    /// It may block for a few milliseconds, so the daemon calls it off its
    /// own thread. `peer` is `None` when the transport could not read it.
    ///
    /// # Errors
    ///
    /// Why the peer is not taken for the program of `provider_id`.
    fn check(
        &self,
        provider_id: &ProviderId,
        peer: Option<PeerProgram>,
    ) -> Result<(), ProgramDoubt>;
}

/// Whether the daemon asks what program a provider is.
#[derive(Clone)]
pub enum ProviderPrograms {
    /// Any program of the user may be a provider: this daemon has no
    /// certificate to compare with.
    AnyOfTheUser,
    /// Only a program this check accepts.
    Checked(Arc<dyn ProviderProgramCheck>),
}

impl ProviderPrograms {
    /// How the daemon's start line names it.
    #[must_use]
    pub const fn name(&self) -> &'static str {
        match self {
            Self::AnyOfTheUser => "any_of_the_user",
            Self::Checked(_) => "signature_checked",
        }
    }

    /// Checks the peer, on a thread where blocking holds up nothing else.
    pub(crate) async fn check(
        &self,
        provider_id: &ProviderId,
        peer: Option<PeerProgram>,
    ) -> Result<(), ProgramDoubt> {
        let Self::Checked(check) = self else {
            return Ok(());
        };
        let check = Arc::clone(check);
        let provider_id = provider_id.clone();
        tokio::task::spawn_blocking(move || check.check(&provider_id, peer))
            .await
            // A check that did not finish has shown nothing.
            .unwrap_or(Err(ProgramDoubt::AnotherProgram))
    }
}

/// The signed programs a macOS daemon accepts, each for one provider id.
#[cfg(target_os = "macos")]
pub struct SignedPrograms {
    /// The daemon's own signing certificate.
    pub certificate: tfii_program_identity::CertificateHash,
    /// Each provider id and its program's signing identifier.
    pub programs: std::collections::BTreeMap<ProviderId, String>,
}

#[cfg(target_os = "macos")]
impl ProviderProgramCheck for SignedPrograms {
    fn check(
        &self,
        provider_id: &ProviderId,
        peer: Option<PeerProgram>,
    ) -> Result<(), ProgramDoubt> {
        // An id with no program of its own is nobody's.
        let identifier = self
            .programs
            .get(provider_id)
            .ok_or(ProgramDoubt::AnotherProgram)?;
        // The kernel gives no token once the peer has gone.
        let token = peer.ok_or(ProgramDoubt::Gone)?;
        tfii_program_identity::macos::check_connected_program(token, identifier, self.certificate)
    }
}
