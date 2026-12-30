//! The daemon on a real socket in a scratch directory, with a manual clock,
//! shared by every ipc test file (datum 0.7). Providers are the shared
//! provider double; consumers are the client library or a raw peer.
#![allow(dead_code)]

use std::collections::VecDeque;
use std::sync::{Arc, Condvar, Mutex, PoisonError};

use tfii_client::{ClientError, ConsumerClient, DaemonEndpoint};
use tfii_protocol::generated::{ClientName, ProviderId, ProviderStatus};
use tfii_provider_contract::fixtures::{
    ScratchDirectory, provided_thing, provider_hello, provider_id,
};
use tfii_provider_contract::provider_double::{ProviderDouble, ProviderDoubleScript};
use tfii_provider_contract::raw_peer::RawPeer;
use tfii_provider_contract::waits::{BACKSTOP, within_backstop};
use tfiid_ipc::clock::ManualClock;
use tfiid_ipc::configuration::{
    DaemonBounds, DaemonConfiguration, OwnedProvider, OwnedProviderTable,
};
use tfiid_ipc::daemon::{Daemon, DaemonSettings};
use tfiid_ipc::events::QuietEventLog;
use tfiid_ipc::peer::{PeerUser, current_user};
use tfiid_ipc::provider_program::{PeerProgram, ProviderPrograms};
use tfiid_ipc::transport::{
    AcceptedConnection, ConnectionListener, PeerCredentials, UnixSocketListener,
};
use tokio::task::JoinHandle;

/// An owned provider that runs as a single instance, as the window provider.
pub const OWNED_SINGLE: &str = "owned-single";
/// An owned provider allowed several sessions.
pub const OWNED_MULTIPLE: &str = "owned-multiple";
/// An enabled provider whose lifecycle belongs to another application, as the
/// browser bridge's native host.
pub const BROWSER_LIKE: &str = "browser-like";
/// A provider id that is not enabled.
pub const NOT_ENABLED: &str = "not-enabled";

/// The test bounds: small, so a test reaches each without many sessions.
pub fn test_bounds() -> DaemonBounds {
    DaemonBounds {
        maximum_sessions_per_provider: 3,
        subscriber_queue_events: 4,
        // No places held back for providers, so a test may fill every place
        // with consumers; the reservation has its own test.
        reserved_provider_connections: 0,
        // Nor anything for owned providers, for the same reason.
        reserved_owned_connections: 0,
        reserved_owned_things: 0,
        reserved_owned_thing_bytes: 0,
        ..DaemonBounds::PROPOSED
    }
}

pub struct TestDaemon {
    pub daemon: Arc<Daemon>,
    pub endpoint: DaemonEndpoint,
    pub clock: Arc<ManualClock>,
    pub bounds: DaemonBounds,
    serving: JoinHandle<()>,
    _scratch: ScratchDirectory,
}

impl Drop for TestDaemon {
    fn drop(&mut self) {
        self.serving.abort();
    }
}

/// What a listener double changes about each accepted peer.
#[derive(Default)]
pub struct PeerRewrite {
    /// Every peer's credentials appear so, to simulate another user at the
    /// peer check boundary, since a test cannot connect as another user for
    /// real.
    pub credentials: Option<PeerCredentials>,
    /// Peer process ids handed out in turn, one to each accepted
    /// connection, as the Windows pipe reads them (WD23); a connection after
    /// they run out has none.
    pub process_ids: Option<VecDeque<u32>>,
    /// What the transport read of each accepted peer's program, in order;
    /// once used up, what it really read.
    pub programs: VecDeque<Option<PeerProgram>>,
}

/// Rewrites every accepted peer as its [`PeerRewrite`] says.
pub struct ImpersonatingListener {
    inner: UnixSocketListener,
    rewrite: PeerRewrite,
}

impl ConnectionListener for ImpersonatingListener {
    type Stream = <UnixSocketListener as ConnectionListener>::Stream;

    async fn accept(&mut self) -> std::io::Result<AcceptedConnection<Self::Stream>> {
        let mut accepted = self.inner.accept().await?;
        if let Some(credentials) = self.rewrite.credentials {
            accepted.peer = credentials;
        }
        if let Some(process_ids) = self.rewrite.process_ids.as_mut() {
            accepted.peer_process_id = process_ids.pop_front();
        }
        if let Some(program) = self.rewrite.programs.pop_front() {
            accepted.peer_program = program;
        }
        Ok(accepted)
    }
}

pub fn start_daemon() -> TestDaemon {
    start_daemon_with(test_bounds(), None)
}

/// Starts a daemon; with `reported_user`, every peer appears to be that user.
pub fn start_daemon_with(bounds: DaemonBounds, reported_user: Option<PeerUser>) -> TestDaemon {
    start_daemon_reporting(bounds, reported_user.map(PeerCredentials::User))
}

/// Starts a daemon; with `reported`, every peer's credentials appear so.
pub fn start_daemon_reporting(
    bounds: DaemonBounds,
    reported: Option<PeerCredentials>,
) -> TestDaemon {
    start_daemon_rewriting(
        bounds,
        reported.map(|credentials| PeerRewrite {
            credentials: Some(credentials),
            ..PeerRewrite::default()
        }),
    )
}

/// Starts a daemon whose transport reads a peer process id for each
/// connection, `process_ids` in the order the connections arrive, as the
/// Windows pipe does (WD23).
pub fn start_daemon_reading_process_ids(process_ids: &[u32]) -> TestDaemon {
    start_daemon_rewriting(
        test_bounds(),
        Some(PeerRewrite {
            process_ids: Some(process_ids.iter().copied().collect()),
            ..PeerRewrite::default()
        }),
    )
}

/// Starts a daemon; with `rewrite`, every accepted peer is rewritten so.
pub fn start_daemon_rewriting(bounds: DaemonBounds, rewrite: Option<PeerRewrite>) -> TestDaemon {
    start_daemon_checking(bounds, ProviderPrograms::AnyOfTheUser, rewrite)
}

/// Starts a daemon that asks `provider_programs` what a provider is.
pub fn start_daemon_checking(
    bounds: DaemonBounds,
    provider_programs: ProviderPrograms,
    rewrite: Option<PeerRewrite>,
) -> TestDaemon {
    let scratch = ScratchDirectory::new();
    let endpoint =
        DaemonEndpoint::for_home_directory(scratch.path()).expect("a short scratch path");
    let daemon_user = current_user().expect("the daemon's own user");
    let clock = Arc::new(ManualClock::new());
    let configuration = DaemonConfiguration::new(
        [OWNED_SINGLE, OWNED_MULTIPLE, BROWSER_LIKE]
            .into_iter()
            .map(provider_id)
            .collect(),
        tfiid_ipc::configuration::RecencyMode::Off,
    )
    .expect("a valid configuration");
    let owned_providers = OwnedProviderTable::new(vec![
        OwnedProvider {
            provider_id: provider_id(OWNED_SINGLE),
            single_instance: true,
        },
        OwnedProvider {
            provider_id: provider_id(OWNED_MULTIPLE),
            single_instance: false,
        },
    ])
    .expect("distinct ids");
    let daemon = Arc::new(
        Daemon::new(DaemonSettings {
            configuration,
            owned_providers,
            bounds,
            daemon_user,
            provider_programs,
            clock: clock.clone(),
            event_log: Arc::new(QuietEventLog),
        })
        .expect("valid settings"),
    );
    let listener = UnixSocketListener::bind(&endpoint, daemon_user).expect("binds");
    let serving_daemon = Arc::clone(&daemon);
    let serving = match rewrite {
        None => tokio::spawn(async move {
            serving_daemon.serve(listener).await;
        }),
        Some(rewrite) => tokio::spawn(async move {
            serving_daemon
                .serve(ImpersonatingListener {
                    inner: listener,
                    rewrite,
                })
                .await;
        }),
    };
    TestDaemon {
        daemon,
        endpoint,
        clock,
        bounds,
        serving,
        _scratch: scratch,
    }
}

/// A consumer hello as raw JSON, with request id 1.
pub fn raw_consumer_hello(major: u32, minor: u32) -> serde_json::Value {
    serde_json::json!({"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer",
        "protocol":{"major":major,"minor":minor},"client_name":"raw"}})
}

/// A provider hello as raw JSON, with request id 1, declaring the browser
/// tab kind; a test adds or changes fields in `params` as it needs.
pub fn raw_provider_hello(provider: &str, display_name: &str) -> serde_json::Value {
    serde_json::json!({"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"provider",
        "protocol":{"major":0,"minor":1},"provider_id":provider,"display_name":display_name,
        "instance_label":display_name,"can_focus":true,
        "kinds":[{"kind":"browser.tab","continuity":"session"}]}})
}

impl TestDaemon {
    pub async fn consumer(&self) -> ConsumerClient {
        self.try_consumer().await.expect("a consumer session")
    }

    pub async fn try_consumer(&self) -> Result<ConsumerClient, ClientError> {
        ConsumerClient::connect(&self.endpoint, ClientName::try_from("test").expect("short")).await
    }

    pub async fn raw_peer(&self) -> RawPeer {
        RawPeer::connect(&self.endpoint).await.expect("connects")
    }

    /// A raw peer that has said hello as a consumer and read its welcome.
    pub async fn consumer_raw_after_hello(&self) -> RawPeer {
        let mut peer = self.raw_peer().await;
        peer.send_json(&raw_consumer_hello(0, 1))
            .await
            .expect("sent");
        let answer = peer.expect_message().await;
        assert_eq!(answer["result"]["method"], "hello");
        peer
    }

    /// A raw peer that has said hello as a consumer at minor version `minor`
    /// of major 0 and been welcomed at that version.
    pub async fn consumer_raw_at_minor(&self, minor: u32) -> RawPeer {
        let mut peer = self.raw_peer().await;
        peer.send_json(&raw_consumer_hello(0, minor))
            .await
            .expect("sent");
        let welcome = peer.expect_message().await;
        assert_eq!(
            welcome["result"]["protocol"],
            serde_json::json!({"major": 0, "minor": minor})
        );
        peer
    }

    /// A Firefox session of the browser like provider holding `count` tabs,
    /// `tab-0` onwards, each titled by `title_of` its index.
    pub async fn provider_of_tabs(
        &self,
        count: usize,
        title_of: impl Fn(usize) -> String,
    ) -> ProviderDouble {
        let things: Vec<(String, String)> = (0..count)
            .map(|index| (format!("tab-{index}"), title_of(index)))
            .collect();
        let borrowed: Vec<(&str, &str)> = things
            .iter()
            .map(|(local, title)| (local.as_str(), title.as_str()))
            .collect();
        self.provider(BROWSER_LIKE, "Firefox", &borrowed)
            .await
            .expect("session")
    }

    /// A provider double reporting `things` as (local id, title).
    pub async fn provider(
        &self,
        provider: &str,
        instance_label: &str,
        things: &[(&str, &str)],
    ) -> Result<ProviderDouble, ClientError> {
        self.provider_with(script(provider, instance_label, things))
            .await
    }

    pub async fn provider_with(
        &self,
        script: ProviderDoubleScript,
    ) -> Result<ProviderDouble, ClientError> {
        let double = ProviderDouble::start(&self.endpoint, script).await?;
        Ok(double)
    }

    /// Waits until the daemon holds exactly `count` live Things, so a test
    /// reads after the provider's reports have been applied.
    pub async fn wait_for_thing_count(&self, count: usize) {
        wait_for_state(&self.daemon, &format!("{count} live Things"), |daemon| {
            live_thing_count(daemon) == count
        })
        .await;
    }

    pub async fn wait_for_session_count(&self, count: usize) {
        wait_for_state(&self.daemon, &format!("{count} live sessions"), |daemon| {
            daemon.live_sessions().len() == count
        })
        .await;
    }

    /// Waits until exactly `count` connections are open, so a place given
    /// back is free before a test takes it again.
    pub async fn wait_for_open_connections(&self, count: usize) {
        wait_for_state(
            &self.daemon,
            &format!("{count} open connections"),
            |daemon| daemon.open_connections() == count,
        )
        .await;
    }

    /// Waits until the daemon has applied everything `double` has sent it. A
    /// status is sent last, and the daemon takes a connection's messages in
    /// order, so once it is counted nothing sent before is still to come.
    pub async fn wait_until_applied(&self, double: &ProviderDouble) {
        let before = self.daemon.counters().status_changes();
        double
            .send_status(ProviderStatus::Healthy)
            .await
            .expect("the session is live");
        self.wait_for_status_after(before).await;
    }

    /// As [`TestDaemon::wait_until_applied`], for a raw provider peer.
    pub async fn wait_until_raw_applied(&self, peer: &mut RawPeer) {
        let before = self.daemon.counters().status_changes();
        peer.send_json(
            &serde_json::json!({"jsonrpc":"2.0","method":"provider.status",
            "params":{"status":{"state":"healthy"}}}),
        )
        .await
        .expect("the session is live");
        self.wait_for_status_after(before).await;
    }

    async fn wait_for_status_after(&self, before: u64) {
        wait_for_state(
            &self.daemon,
            "the status sent after the provider's reports",
            |daemon| daemon.counters().status_changes() > before,
        )
        .await;
    }

    /// Waits until the daemon's state meets a condition that follows a
    /// message already sent on another connection.
    #[track_caller]
    pub fn wait_for(&self, condition: impl Fn(&Daemon) -> bool) -> impl Future<Output = ()> {
        let caller = std::panic::Location::caller();
        async move {
            let awaited = format!("the daemon's state awaited at {caller}");
            wait_for_state(&self.daemon, &awaited, condition).await;
        }
    }

    pub fn session_count_of(&self, provider: &str) -> usize {
        let wanted: ProviderId = provider_id(provider);
        self.daemon
            .live_sessions()
            .iter()
            .filter(|session| session.provider_id == wanted)
            .count()
    }
}

/// Waits until `daemon` meets `condition`, looking again at each change to
/// its state.
pub async fn wait_for_state(daemon: &Daemon, awaited: &str, condition: impl Fn(&Daemon) -> bool) {
    within_backstop(awaited, async {
        loop {
            let changed = daemon.changed();
            if condition(daemon) {
                return;
            }
            changed.await;
        }
    })
    .await;
}

pub fn live_thing_count(daemon: &Daemon) -> usize {
    daemon
        .live_sessions()
        .iter()
        .map(|session| session.thing_count)
        .sum()
}

pub fn script(
    provider: &str,
    instance_label: &str,
    things: &[(&str, &str)],
) -> ProviderDoubleScript {
    ProviderDoubleScript::new(
        provider_hello(provider, instance_label),
        things
            .iter()
            .map(|(local, title)| provided_thing(local, title))
            .collect(),
    )
}

/// The id the daemon gave the only Thing with this title.
pub async fn id_of_title(
    consumer: &mut ConsumerClient,
    title: &str,
) -> tfii_protocol::generated::ThingId {
    let (things, _) = consumer
        .list(tfii_protocol::generated::ListLimit::new_const(1000), None)
        .await
        .expect("listed");
    things
        .into_iter()
        .find(|thing| thing.details.title.as_str() == title)
        .unwrap_or_else(|| panic!("no Thing titled {title}"))
        .id
}

/// Asks for the providers as request `id`, and gives the next message.
pub async fn ask_for_providers(peer: &mut RawPeer, id: u32) -> serde_json::Value {
    peer.send_json(&serde_json::json!({
        "jsonrpc": "2.0", "id": id, "method": "providers.list", "params": {}
    }))
    .await
    .expect("sent");
    peer.expect_message().await
}

/// Where an event log that is stuck, as on a stderr nobody reads, waits
/// until the test opens it.
#[derive(Default)]
pub struct Gate {
    open: Mutex<bool>,
    opened: Condvar,
}

impl Gate {
    pub fn open(&self) {
        *self.open.lock().unwrap_or_else(PoisonError::into_inner) = true;
        self.opened.notify_all();
    }

    /// Were the daemon to write its log itself, this would hold the test's
    /// own thread, which no backstop there could end. So the gate opens at
    /// the backstop, for good, and the counts then show what went wrong.
    pub fn pass(&self) {
        let open = self.open.lock().unwrap_or_else(PoisonError::into_inner);
        let (mut open, _) = self
            .opened
            .wait_timeout_while(open, BACKSTOP, |open| !*open)
            .unwrap_or_else(PoisonError::into_inner);
        *open = true;
    }
}
