//! The daemon: its settings, its accept loop, and what it reports about
//! itself.

use std::sync::Arc;
use std::time::Duration;

use tfiid_registry::{
    AliasRuleSet, Registry, RegistryCounters, RegistryLimits, SessionDescription,
};

use crate::clock::DaemonClock;
use crate::configuration::{
    ConfigurationError, DaemonBounds, DaemonConfiguration, OwnedProviderTable,
};
use crate::connection::serve_connection;
use crate::events::{DaemonCounters, EventLog, RefusalCategory};
use crate::peer::{PeerUser, PeerUserCheck};
use crate::state::DaemonShared;
use crate::transport::ConnectionListener;

/// How long the accept loop pauses after a failed accept, such as running out
/// of file descriptors, so a persistent failure is retried at a bounded rate
/// rather than in a tight loop.
pub const ACCEPT_RETRY_PAUSE: Duration = Duration::from_millis(100);

/// Everything the composition root supplies.
pub struct DaemonSettings {
    pub configuration: DaemonConfiguration,
    pub owned_providers: OwnedProviderTable,
    pub bounds: DaemonBounds,
    /// The user the daemon runs as; every peer must be this user.
    pub daemon_user: PeerUser,
    pub clock: Arc<dyn DaemonClock>,
    pub event_log: Arc<dyn EventLog>,
}

/// The running daemon's core, independent of how connections arrive.
pub struct Daemon {
    shared: Arc<DaemonShared>,
}

impl Daemon {
    /// # Errors
    ///
    /// When a bound is invalid.
    pub fn new(settings: DaemonSettings) -> Result<Self, ConfigurationError> {
        settings.bounds.validate()?;
        let registry = Registry::new(
            RegistryLimits {
                maximum_sessions_per_provider: settings.bounds.maximum_sessions_per_provider,
                maximum_things_per_session: settings.bounds.maximum_things_per_session,
            },
            // Alias rules come from the configuration file, whose format is
            // not settled (see the configuration seam); none until then.
            AliasRuleSet::default(),
        );
        Ok(Self {
            shared: Arc::new(DaemonShared::new(
                registry,
                settings.configuration,
                settings.owned_providers,
                settings.bounds,
                PeerUserCheck::new(settings.daemon_user),
                settings.clock,
                settings.event_log,
            )),
        })
    }

    /// Accepts connections for ever, each served on its own task. It never
    /// starts a process: providers whose lifecycle tfii owns are started by
    /// their own `LaunchAgent`s (WD2).
    pub async fn serve<Listener: ConnectionListener>(&self, mut listener: Listener) {
        loop {
            if let Ok(accepted) = listener.accept().await {
                tokio::spawn(serve_connection(Arc::clone(&self.shared), accepted));
            } else {
                self.shared.refuse(RefusalCategory::AcceptFailed);
                self.shared.clock.sleep(ACCEPT_RETRY_PAUSE).await;
            }
        }
    }

    /// A copy of the daemon's counters.
    #[must_use]
    pub fn counters(&self) -> DaemonCounters {
        self.shared.lock().counters.clone()
    }

    /// A copy of the registry's counters.
    #[must_use]
    pub fn registry_counters(&self) -> RegistryCounters {
        self.shared.lock().registry.counters().clone()
    }

    /// Every live provider session, with its Thing count.
    #[must_use]
    pub fn live_sessions(&self) -> Vec<SessionDescription> {
        self.shared.lock().registry.sessions()
    }

    /// The most events any subscriber holds queued now.
    #[must_use]
    pub fn largest_subscriber_queue(&self) -> usize {
        self.shared.lock().largest_subscriber_queue()
    }
}
