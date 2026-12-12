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
use tfii_protocol::generated::{PROTOCOL_VERSION, ProviderId};
use tfiid_ipc::clock::RuntimeClock;
use tfiid_ipc::configuration::{
    ConfigurationError, DaemonBounds, DaemonConfiguration, OwnedProvider, OwnedProviderTable,
    RecencyMode,
};
use tfiid_ipc::daemon::{Daemon, DaemonSettings};
use tfiid_ipc::events::EventLog;
use tfiid_ipc::peer::PeerUser;
use tfiid_ipc::transport::BindError;

/// The providers tfii owns, each with whether it runs as a single instance
/// (section 15). Built into the daemon, never read from a hello. The window
/// providers run one per user session, so a second claiming the same id is
/// refused.
pub const OWNED_PROVIDERS: [(&str, bool); 2] = [("macos-windows", true), ("win32-windows", true)];

/// The browser bridge's native host. Each browser and profile starts its own,
/// so its lifecycle belongs to the browser and it is not in the owned table.
pub const BROWSER_BRIDGE_PROVIDER_ID: &str = "browser-bridge";

/// The platform's listener.
#[cfg(unix)]
pub type PlatformListener = tfiid_ipc::transport::UnixSocketListener;
/// The platform's listener: on Windows it refuses to bind until WD15's named
/// pipe is built.
#[cfg(windows)]
pub type PlatformListener = tfiid_ipc::transport::WindowsNamedPipeListener;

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
        .unwrap_or_else(|_| unreachable!("three providers are within the enabled bound"))
}

/// Why the daemon could not start.
#[derive(Debug)]
pub enum StartError {
    Configuration(ConfigurationError),
    Bind(BindError),
    /// The daemon's own user could not be read.
    UserUnknown,
    /// No socket path: no home directory, or no transport on this platform.
    EndpointUnknown,
    /// The async runtime could not start.
    RuntimeUnavailable,
}

/// The configuration's source, named in the start line: in memory until
/// section 15's file format is settled.
pub const CONFIGURATION_SOURCE: &str = "in_memory_seam_pending_section_15";

/// The structured line written when the daemon starts listening: the
/// protocol version it speaks and where its configuration came from. It
/// names no path (section 21), not even the daemon's own socket, which lies
/// in the user's home directory.
#[must_use]
pub fn started_line() -> String {
    serde_json::json!({
        "event": "daemon_started",
        "protocol": PROTOCOL_VERSION,
        "configuration": CONFIGURATION_SOURCE,
    })
    .to_string()
}

impl StartError {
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
            Self::Bind(BindError::TransportUnavailable(_)) => "transport_unavailable",
            Self::Bind(BindError::Io(_)) => "bind_failed",
            Self::UserUnknown => "user_unknown",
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
                "something other than a socket is at the socket path".to_owned()
            }
            Self::Bind(BindError::DaemonAlreadyListening) => {
                "another daemon holds the daemon lock".to_owned()
            }
            Self::Bind(BindError::LockPathTaken) => {
                "something other than a plain file is at the daemon lock file, tfiid.lock"
                    .to_owned()
            }
            Self::Bind(BindError::TransportUnavailable(_)) => {
                "no transport is built for this platform".to_owned()
            }
            Self::UserUnknown => "the daemon's own user could not be read".to_owned(),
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
pub fn compose(
    endpoint: &DaemonEndpoint,
    daemon_user: PeerUser,
    event_log: Arc<dyn EventLog>,
) -> Result<(Daemon, PlatformListener), StartError> {
    let daemon = Daemon::new(DaemonSettings {
        configuration: in_memory_configuration(),
        owned_providers: owned_provider_table(),
        bounds: DaemonBounds::PROPOSED,
        daemon_user,
        clock: Arc::new(RuntimeClock),
        event_log,
    })
    .map_err(StartError::Configuration)?;
    let listener = PlatformListener::bind(endpoint, daemon_user).map_err(StartError::Bind)?;
    Ok((daemon, listener))
}
