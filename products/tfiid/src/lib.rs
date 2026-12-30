//! The tfii daemon's composition root (WE5): it builds the configuration, the
//! owned provider table and the bounds, binds the platform's listener and
//! hands both to the daemon. Everything else lives in the crates it wires.
//!
//! # Seams awaiting the author
//!
//! - The configuration file's format is not settled (section 15), so
//!   [`in_memory_configuration`] builds the configuration in memory. The file
//!   reader, when it comes, returns the same `DaemonConfiguration`.
//! - The provider ids below are proposals: no provider exists yet to fix
//!   them. WE6 and WE7 name their providers; the table follows.
#![forbid(unsafe_code)]

use std::collections::BTreeSet;
use std::sync::Arc;

use tfii_client::DaemonEndpoint;
use tfii_client::endpoint::EndpointError;
use tfii_protocol::generated::{PROTOCOL_VERSION, ProviderId};
use tfiid_ipc::clock::RuntimeClock;
use tfiid_ipc::configuration::{
    ConfigurationError, DaemonBounds, DaemonConfiguration, OwnedProvider, OwnedProviderTable,
    RecencyMode,
};
use tfiid_ipc::daemon::{Daemon, DaemonSettings};
use tfiid_ipc::events::EventLog;
use tfiid_ipc::peer::PeerUser;
use tfiid_ipc::provider_program::ProviderPrograms;
use tfiid_ipc::transport::BindError;

/// The providers tfii owns, each with whether it runs as a single instance
/// (section 15). Built into the daemon, never read from a hello. The window
/// providers run one per user session, so a second claiming the same id is
/// refused. Only this platform's own, so the other's id is nobody's to take.
pub const OWNED_PROVIDERS: [(&str, bool); 1] = [(
    if cfg!(windows) {
        "win32-windows"
    } else {
        "macos-windows"
    },
    true,
)];

/// The browser bridge's native host. Each browser and profile starts its own,
/// so its lifecycle belongs to the browser and it is not in the owned table.
pub const BROWSER_BRIDGE_PROVIDER_ID: &str = "browser-bridge";

/// The program each provider id belongs to, by the signing identifier
/// `packaging/macos/packaging-library.sh` gives it (WD12). A test holds the
/// two to each other, since a program renamed in one alone would be refused.
#[cfg(target_os = "macos")]
pub const PROVIDER_SIGNING_IDENTIFIERS: [(&str, &str); 2] = [
    (
        "macos-windows",
        "io.github.thescottbot.tfii-provider-macos-windows",
    ),
    (
        BROWSER_BRIDGE_PROVIDER_ID,
        "io.github.thescottbot.tfii-browser-native-host",
    ),
];

/// Whether this daemon asks what program a provider is, which its own
/// signature alone decides: signed with a certificate it does, and signed ad
/// hoc or not at all, as a development build is, it has nothing to compare
/// with (WD6).
///
/// # Errors
///
/// When its own signature cannot be read, which is never taken for having
/// none.
#[cfg(target_os = "macos")]
pub fn provider_programs() -> Result<ProviderPrograms, StartError> {
    tfii_program_identity::macos::own_signature()
        .map(provider_programs_for)
        .map_err(|_| StartError::OwnSignatureUnreadable)
}

/// As [`provider_programs`], for a daemon signed so.
#[cfg(target_os = "macos")]
#[must_use]
pub fn provider_programs_for(own: tfii_program_identity::OwnSignature) -> ProviderPrograms {
    use tfii_program_identity::OwnSignature;
    use tfiid_ipc::provider_program::SignedPrograms;
    match own {
        OwnSignature::WithoutCertificate => ProviderPrograms::AnyOfTheUser,
        OwnSignature::Certificate(certificate) => {
            ProviderPrograms::Checked(Arc::new(SignedPrograms {
                certificate,
                programs: PROVIDER_SIGNING_IDENTIFIERS
                    .iter()
                    .map(|(provider_id, identifier)| {
                        (provider_id_of(provider_id), (*identifier).to_owned())
                    })
                    .collect(),
            }))
        }
    }
}

/// Any program of the user, until T80 settles what is asked on Windows.
///
/// # Errors
///
/// None.
#[cfg(not(target_os = "macos"))]
pub fn provider_programs() -> Result<ProviderPrograms, StartError> {
    Ok(ProviderPrograms::AnyOfTheUser)
}

/// The platform's listener: the Unix domain socket on macOS.
#[cfg(unix)]
pub type PlatformListener = tfiid_ipc::transport::UnixSocketListener;
/// The platform's listener: the per user, per session named pipe on Windows
/// (WD15).
#[cfg(windows)]
pub type PlatformListener = tfiid_ipc::transport::NamedPipeListener;

fn provider_id_of(text: &str) -> ProviderId {
    ProviderId::try_from(text)
        .unwrap_or_else(|_| unreachable!("every built in provider id is a short, valid id"))
}

/// The owned provider table.
#[must_use]
pub fn owned_provider_table() -> OwnedProviderTable {
    OwnedProviderTable::new(
        OWNED_PROVIDERS
            .iter()
            .map(|(provider_id, single_instance)| OwnedProvider {
                provider_id: provider_id_of(provider_id),
                single_instance: *single_instance,
            })
            .collect(),
    )
    .unwrap_or_else(|_| unreachable!("the built in table names each provider once"))
}

/// The configuration, built in memory until the file format is settled:
/// every owned provider and the browser bridge enabled, recency ranking off
/// (its default, section 15).
#[must_use]
pub fn in_memory_configuration() -> DaemonConfiguration {
    let enabled: BTreeSet<ProviderId> = OWNED_PROVIDERS
        .iter()
        .map(|(provider_id, _)| *provider_id)
        .chain([BROWSER_BRIDGE_PROVIDER_ID])
        .map(provider_id_of)
        .collect();
    DaemonConfiguration::new(enabled, RecencyMode::Off)
        .unwrap_or_else(|_| unreachable!("two providers are within the enabled bound"))
}

/// Why the daemon could not start.
#[derive(Debug)]
pub enum StartError {
    Configuration(ConfigurationError),
    Bind(BindError),
    /// The daemon's own user could not be read; on Windows, its security
    /// identifier or its session id.
    UserUnknown,
    /// The daemon's own signature could not be read, or its file no longer
    /// holds the program that is running.
    OwnSignatureUnreadable,
    /// No socket path: no home directory, or a path too long.
    EndpointUnknown,
    /// The async runtime could not start.
    RuntimeUnavailable,
}

/// The configuration's source, named in the start line: in memory until
/// section 15's file format is settled.
pub const CONFIGURATION_SOURCE: &str = "in_memory_seam_pending_section_15";

/// The structured line written when the daemon starts listening: the
/// protocol version it speaks, where its configuration came from, and whether
/// it asks what program a provider is. It
/// names no path (section 21), not even the daemon's own socket, which lies
/// in the user's home directory.
#[must_use]
pub fn started_line(provider_programs: &ProviderPrograms) -> String {
    serde_json::json!({
        "event": "daemon_started",
        "protocol": PROTOCOL_VERSION,
        "configuration": CONFIGURATION_SOURCE,
        "provider_programs": provider_programs.name(),
    })
    .to_string()
}

impl StartError {
    /// Why the daemon has no endpoint: on Windows, a user or session that
    /// could not be read is `user_unknown`, as TRANSPORT.md says; anything
    /// else is `endpoint_unknown`.
    #[must_use]
    pub const fn from_endpoint_error(endpoint_error: &EndpointError) -> Self {
        match endpoint_error {
            EndpointError::UserUnknown => Self::UserUnknown,
            EndpointError::HomeDirectoryUnknown
            | EndpointError::NotAbsolute
            | EndpointError::PathTooLong { .. }
            | EndpointError::NoParentDirectory
            | EndpointError::PipeNameInvalid(_) => Self::EndpointUnknown,
        }
    }

    /// The failure's category, as the start failure line gives it.
    #[must_use]
    pub const fn category(&self) -> &'static str {
        match self {
            Self::Configuration(_) => "configuration_refused",
            Self::Bind(BindError::DirectoryNotPrivate { .. }) => "directory_not_private",
            Self::Bind(BindError::DirectoryOwnedByAnotherUser) => "directory_owned_by_another_user",
            Self::Bind(BindError::DirectoryIsALink) => "directory_is_a_link",
            Self::Bind(BindError::SocketPathTaken) => "socket_path_taken",
            Self::Bind(BindError::LockPathTaken) => "lock_path_taken",
            Self::Bind(BindError::DaemonAlreadyListening) => "daemon_already_listening",
            Self::Bind(BindError::PipeNameTaken) => "pipe_name_taken",
            Self::Bind(BindError::Io(_)) => "bind_failed",
            Self::UserUnknown => "user_unknown",
            Self::OwnSignatureUnreadable => "own_signature_unreadable",
            Self::EndpointUnknown => "endpoint_unknown",
            Self::RuntimeUnavailable => "runtime_unavailable",
        }
    }

    /// The failure's detail for the start failure line: the kind of an OS
    /// error, never its message, and otherwise a fixed phrase.
    #[must_use]
    pub fn detail(&self) -> String {
        match self {
            Self::Bind(BindError::Io(os_error)) => format!("{:?}", os_error.kind()),
            Self::Bind(BindError::DirectoryNotPrivate { mode }) => {
                format!("the socket directory has mode {mode:o}, not 700")
            }
            Self::Configuration(_) => "the configuration's bounds were refused".to_owned(),
            Self::Bind(BindError::DirectoryOwnedByAnotherUser) => {
                "the socket directory belongs to another user".to_owned()
            }
            Self::Bind(BindError::DirectoryIsALink) => {
                "the socket directory is a symbolic link".to_owned()
            }
            Self::Bind(BindError::SocketPathTaken) => {
                "something other than the user's own socket is at tfiid.sock, or at tfiid.new, \
                 the name it is made under"
                    .to_owned()
            }
            Self::Bind(BindError::DaemonAlreadyListening) => {
                "another daemon of this user is listening".to_owned()
            }
            Self::Bind(BindError::PipeNameTaken) => {
                "the pipe's name is held by a process that is not a tfii daemon of this user; \
                 it may be another user's, keeping tfii out"
                    .to_owned()
            }
            Self::Bind(BindError::LockPathTaken) => {
                "something other than a plain file is at the daemon lock file, tfiid.lock"
                    .to_owned()
            }
            Self::UserUnknown => "the daemon's own user could not be read".to_owned(),
            Self::OwnSignatureUnreadable => {
                "the daemon's own signature could not be read, or its file was replaced as it \
                 started"
                    .to_owned()
            }
            Self::EndpointUnknown => "no socket path".to_owned(),
            Self::RuntimeUnavailable => "the runtime could not start".to_owned(),
        }
    }
}

/// The structured line written when the daemon cannot start, with the
/// failure's category and its detail, which never carries an OS message, as
/// those often name paths (section 21).
#[must_use]
pub fn start_failed_line(failure: &StartError) -> String {
    serde_json::json!({
        "event": "daemon_start_failed",
        "category": failure.category(),
        "detail": failure.detail(),
    })
    .to_string()
}

impl std::fmt::Display for StartError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Configuration(configuration_error) => {
                write!(
                    formatter,
                    "the configuration was refused: {configuration_error}"
                )
            }
            Self::Bind(bind_error) => {
                write!(formatter, "the daemon could not listen: {bind_error}")
            }
            Self::UserUnknown => write!(formatter, "the daemon's own user could not be read"),
            Self::OwnSignatureUnreadable => {
                write!(formatter, "the daemon's own signature could not be read")
            }
            Self::EndpointUnknown => write!(formatter, "no socket path"),
            Self::RuntimeUnavailable => write!(formatter, "the runtime could not start"),
        }
    }
}

impl std::error::Error for StartError {}

/// Builds the daemon and binds its listener at `endpoint`.
///
/// # Errors
///
/// When the bounds are refused, or the listener cannot bind.
pub async fn compose(
    endpoint: &DaemonEndpoint,
    daemon_user: PeerUser,
    provider_programs: ProviderPrograms,
    event_log: Arc<dyn EventLog>,
) -> Result<(Daemon, PlatformListener), StartError> {
    let daemon = Daemon::new(DaemonSettings {
        configuration: in_memory_configuration(),
        owned_providers: owned_provider_table(),
        bounds: DaemonBounds::PROPOSED,
        daemon_user,
        provider_programs,
        clock: Arc::new(RuntimeClock),
        event_log,
    })
    .map_err(StartError::Configuration)?;
    // Binding a socket does not wait; it is awaited all the same so compose
    // has one signature on every platform.
    #[cfg(unix)]
    let bound = std::future::ready(PlatformListener::bind(endpoint, daemon_user)).await;
    // On Windows, binding may reach the holder of a held name to say which
    // failure it is (TRANSPORT.md, section 1, Windows, step 3).
    #[cfg(windows)]
    let bound = PlatformListener::bind(endpoint, daemon_user).await;
    let listener = bound.map_err(StartError::Bind)?;
    Ok((daemon, listener))
}

#[cfg(test)]
mod tests {
    use tfiid_ipc::transport::BindError;

    use tfii_client::endpoint::EndpointError;

    use super::{StartError, start_failed_line};

    #[test]
    fn a_pipe_name_held_by_anything_but_a_daemon_of_the_user_has_its_own_category() {
        let failure = StartError::Bind(BindError::PipeNameTaken);
        assert_eq!(failure.category(), "pipe_name_taken");
        assert!(
            failure.detail().contains("another user"),
            "{}",
            failure.detail()
        );
        let written: serde_json::Value =
            serde_json::from_str(&start_failed_line(&failure)).expect("one JSON object");
        assert_eq!(written["category"], "pipe_name_taken");
    }

    #[test]
    fn an_endpoint_without_a_readable_user_stops_the_daemon_as_user_unknown() {
        let failure = StartError::from_endpoint_error(&EndpointError::UserUnknown);
        assert_eq!(failure.category(), "user_unknown");
        assert_eq!(failure.category(), EndpointError::UserUnknown.category());
        let failure = StartError::from_endpoint_error(&EndpointError::HomeDirectoryUnknown);
        assert_eq!(failure.category(), "endpoint_unknown");
    }

    #[test]
    fn a_daemon_of_the_user_already_listening_keeps_its_category_on_every_platform() {
        assert_eq!(
            StartError::Bind(BindError::DaemonAlreadyListening).category(),
            "daemon_already_listening"
        );
    }
}
