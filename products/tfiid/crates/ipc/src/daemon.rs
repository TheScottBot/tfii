//! The daemon: its settings, its accept loop, and what it reports about
//! itself.

use std::future::Future;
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

/// Epoch bases are drawn below this, leaving as many epochs again above
/// every base: 2 to the 52, half the protocol's epoch bound.
const EPOCH_BASE_RANGE: u64 = 1 << 52;

/// This run's epoch base, drawn from the operating system's random
/// generator through the standard library's hasher seed, so no dependency
/// is added.
///
/// Random rather than the start time: a clock can be set back, by hand or
/// by time synchronisation, and a run would then repeat an earlier run's
/// epochs, while a random base repeats only by chance. Two runs' epochs
/// overlap only if one base falls within the other run's issued epochs, a
/// chance of the epochs issued over 2 to the 52; a run that opens a million
/// sessions makes it about one in four thousand million.
fn run_epoch_base() -> i64 {
    use std::hash::{BuildHasher, Hasher};
    let drawn = std::hash::RandomState::new().build_hasher().finish() % EPOCH_BASE_RANGE;
    i64::try_from(drawn).unwrap_or_else(|_| unreachable!("below 2 to the 52"))
}

impl Daemon {
    /// # Errors
    ///
    /// When a bound is invalid.
    pub fn new(settings: DaemonSettings) -> Result<Self, ConfigurationError> {
        settings.bounds.validate()?;
        let registry = Registry::issuing_epochs_after(
            RegistryLimits {
                maximum_sessions_per_provider: settings.bounds.maximum_sessions_per_provider,
                maximum_things_per_session: settings.bounds.maximum_things_per_session,
            },
            // Alias rules come from the configuration file, whose format is
            // not settled (see the configuration seam); none until then.
            AliasRuleSet::default(),
            run_epoch_base(),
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

    /// The connections open now, whether or not they have said hello.
    #[must_use]
    pub fn open_connections(&self) -> usize {
        self.shared.lock().open_connections
    }

    /// Ends at the first change to the daemon's state after this call, so
    /// whoever waits for a state looks again only when it may have come. Take
    /// it before looking, or a change in between is missed.
    pub fn changed(&self) -> impl Future<Output = ()> + '_ {
        self.shared.changed()
    }

    /// The most events any subscriber holds queued now.
    #[must_use]
    pub fn largest_subscriber_queue(&self) -> usize {
        self.shared.lock().largest_subscriber_queue()
    }
}
