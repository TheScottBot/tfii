//! Fixtures shared by every test of the provider, so none is written twice
//! (datum 0.7). Every application and title is invented (datum 0.17 item 17).

use std::time::{Duration, Instant};

#[cfg(unix)]
use tfii_client::{DaemonEndpoint, DaemonWait};
use tfii_protocol::generated::{DegradedReason, ProvidedThing, ProviderChange, ProviderStatus};
#[cfg(unix)]
use tfii_provider_macos_windows::provider_session::{
    EngineLink, SessionEnd, SessionLink, drive_provider, link_pair, serve_session_until,
    serve_session_waiting,
};
use tfii_provider_macos_windows::provider_values::{ProviderBounds, ProviderTimings};
use tfii_provider_macos_windows::window_provider::{Outgoing, WindowProvider};
use tfii_provider_macos_windows::window_system::PlatformSignal;
#[cfg(unix)]
use tfii_provider_macos_windows::window_system::WindowSystem;

use crate::window_system_double::WindowSystemDouble;

pub const EDITOR: u32 = 101;
pub const EDITOR_BUNDLE: &str = "org.example.editor";
pub const EDITOR_NAME: &str = "Editor";
pub const FILES: u32 = 102;
pub const FILES_BUNDLE: &str = "org.example.files";
pub const FILES_NAME: &str = "Files";
pub const CHAT: u32 = 103;
pub const CHAT_BUNDLE: &str = "org.example.chat";
pub const CHAT_NAME: &str = "Chat";

/// A trusted double running the editor with two windows and the chat
/// application with one.
#[must_use]
pub fn desk_with_three_windows() -> WindowSystemDouble {
    let double = WindowSystemDouble::trusted();
    double.launch(EDITOR, EDITOR_BUNDLE, EDITOR_NAME);
    double.open(EDITOR, 1, "Plan of the week");
    double.open(EDITOR, 2, "Shopping list");
    double.launch(CHAT, CHAT_BUNDLE, CHAT_NAME);
    double.open(CHAT, 3, "General channel");
    double
}

/// The provider over a clone of the double, with the standard timings and
/// bounds.
#[must_use]
pub fn provider_over(double: &WindowSystemDouble) -> WindowProvider<WindowSystemDouble> {
    provider_with_bounds(double, ProviderBounds::STANDARD)
}

/// A provider over `double`, started at time zero, with its clock and what
/// it sent at the start.
#[must_use]
pub fn started_over(
    double: &WindowSystemDouble,
) -> (WindowProvider<WindowSystemDouble>, TestClock, Vec<Outgoing>) {
    let clock = TestClock::new();
    let mut provider = provider_over(double);
    let sent = provider.start(clock.at(0));
    (provider, clock, sent)
}

/// As [`started_over`], with the snapshot the start sent.
#[must_use]
pub fn started_with_snapshot(
    double: &WindowSystemDouble,
) -> (
    WindowProvider<WindowSystemDouble>,
    TestClock,
    Vec<ProvidedThing>,
) {
    let (provider, clock, sent) = started_over(double);
    let snapshot = snapshot_in(&sent).expect("the start sends a snapshot");
    (provider, clock, snapshot)
}

/// The editor's observer reports a change at `at`.
pub fn editor_signalled(provider: &mut WindowProvider<WindowSystemDouble>, at: Instant) {
    provider.note_signals(vec![PlatformSignal::WindowsChanged(EDITOR)], at);
}

/// The published Thing titled `title`.
#[must_use]
pub fn thing_titled<'things>(
    things: &'things [ProvidedThing],
    title: &str,
) -> &'things ProvidedThing {
    things
        .iter()
        .find(|thing| thing.details.title.as_str() == title)
        .unwrap_or_else(|| panic!("no Thing titled {title}"))
}

#[must_use]
pub fn provider_with_bounds(
    double: &WindowSystemDouble,
    bounds: ProviderBounds,
) -> WindowProvider<WindowSystemDouble> {
    WindowProvider::new(
        double.clone(),
        double.clock(),
        ProviderTimings::STANDARD,
        bounds,
    )
}

// The two sessions below connect to the daemon double, which is built on
// Unix alone until the Windows transport of WD15 exists.

/// One session of the provider over the double, connected to `endpoint`,
/// with the same session code and driver the executable uses: the driver on
/// a thread of its own, as on the main thread in the executable, and the
/// session on the async runtime. It ends when the session does.
#[cfg(unix)]
pub async fn provider_session(double: WindowSystemDouble, endpoint: DaemonEndpoint) {
    let _ = provider_session_until(double, endpoint, std::future::pending()).await;
}

/// As [`provider_session`], asked to stop when `shutdown` completes, giving
/// how the session ended.
#[cfg(unix)]
pub async fn provider_session_until(
    double: WindowSystemDouble,
    endpoint: DaemonEndpoint,
    shutdown: impl std::future::Future<Output = ()>,
) -> SessionEnd {
    beside_the_driver(&double, |session_link| async move {
        serve_session_until(&endpoint, session_link, shutdown).await
    })
    .await
}

/// As [`provider_session_until`], waiting for the daemon as `wait` says and
/// sending each line the session writes to `lines`.
#[cfg(unix)]
pub async fn provider_session_waiting(
    double: WindowSystemDouble,
    endpoint: DaemonEndpoint,
    shutdown: impl std::future::Future<Output = ()>,
    wait: DaemonWait,
    lines: std::sync::mpsc::Sender<String>,
) -> SessionEnd {
    beside_the_driver(&double, |session_link| async move {
        serve_session_waiting(&endpoint, session_link, shutdown, &wait, |line| {
            let _ = lines.send(line);
        })
        .await
    })
    .await
}

/// Runs `session` over a new link, with the provider over the double driven
/// on a thread of its own, and waits for both to end.
#[cfg(unix)]
async fn beside_the_driver<Session>(
    double: &WindowSystemDouble,
    session: impl FnOnce(SessionLink) -> Session,
) -> SessionEnd
where
    Session: std::future::Future<Output = SessionEnd>,
{
    let (session_link, engine_link) = link_pair(double.waker(), double.clock());
    drive_on_its_own_thread(double, provider_over(double), engine_link);
    let session_end = session(session_link).await;
    double
        .wait_for("the provider's driver to return", |state| {
            state.driver_ended
        })
        .await;
    session_end
}

/// Drives `provider` on a thread of its own, as the executable does on its
/// main thread, telling the double of each line it writes and of its return.
#[cfg(unix)]
pub fn drive_on_its_own_thread<System>(
    double: &WindowSystemDouble,
    provider: WindowProvider<System>,
    link: EngineLink,
) where
    System: WindowSystem + Send + 'static,
    System::Window: Send,
{
    /// Tells of the return even when the driver panics.
    struct Returning(WindowSystemDouble);
    impl Drop for Returning {
        fn drop(&mut self) {
            self.0.change(|state| state.driver_ended = true);
        }
    }
    double.change(|state| state.driver_ended = false);
    let returning = Returning(double.clone());
    std::thread::spawn(move || {
        let returning = returning;
        drive_provider(provider, link, &mut |line| {
            returning.0.change(|state| state.lines.push(line));
        });
    });
}

/// Times relative to one start, so tests read in milliseconds.
#[derive(Debug, Clone, Copy)]
pub struct TestClock {
    start: Instant,
}

impl TestClock {
    #[must_use]
    pub fn new() -> Self {
        Self {
            start: Instant::now(),
        }
    }

    #[must_use]
    pub fn at(self, milliseconds: u64) -> Instant {
        self.start + Duration::from_millis(milliseconds)
    }
}

/// A published change, reduced to what tests compare.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChangeSummary {
    Added { local_id: String, title: String },
    Changed { local_id: String, title: String },
    Removed { local_id: String },
}

/// Every change in the messages, in order.
#[must_use]
pub fn changes_in(outgoing: &[Outgoing]) -> Vec<ChangeSummary> {
    outgoing
        .iter()
        .filter_map(|message| match message {
            Outgoing::Changes(changes) => Some(changes),
            _ => None,
        })
        .flatten()
        .map(|change| match change {
            ProviderChange::Added { thing } => ChangeSummary::Added {
                local_id: thing.local_id.to_string(),
                title: thing.details.title.to_string(),
            },
            ProviderChange::Changed { thing } => ChangeSummary::Changed {
                local_id: thing.local_id.to_string(),
                title: thing.details.title.to_string(),
            },
            ProviderChange::Removed { local_id } => ChangeSummary::Removed {
                local_id: local_id.to_string(),
            },
        })
        .collect()
}

/// The Things of the last snapshot in the messages, if any.
#[must_use]
pub fn snapshot_in(outgoing: &[Outgoing]) -> Option<Vec<ProvidedThing>> {
    outgoing.iter().rev().find_map(|message| match message {
        Outgoing::Snapshot(things) => Some(things.clone()),
        _ => None,
    })
}

/// The titles of Things, in order.
#[must_use]
pub fn titles_of(things: &[ProvidedThing]) -> Vec<String> {
    things
        .iter()
        .map(|thing| thing.details.title.to_string())
        .collect()
}

/// A status, reduced to what tests compare.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusSummary {
    Healthy,
    Degraded(DegradedReason),
}

/// Every status in the messages, in order.
#[must_use]
pub fn statuses_in(outgoing: &[Outgoing]) -> Vec<StatusSummary> {
    outgoing
        .iter()
        .filter_map(|message| match message {
            Outgoing::Status(ProviderStatus::Healthy) => Some(StatusSummary::Healthy),
            Outgoing::Status(ProviderStatus::Degraded { reason, .. }) => {
                Some(StatusSummary::Degraded(*reason))
            }
            _ => None,
        })
        .collect()
}

/// The local id of the published Thing with this title.
#[must_use]
pub fn local_id_titled(things: &[ProvidedThing], title: &str) -> String {
    things
        .iter()
        .find(|thing| thing.details.title.as_str() == title)
        .map_or_else(
            || panic!("no Thing titled {title}"),
            |thing| thing.local_id.to_string(),
        )
}

/// A Thing as JSON, for asserting on its whole published shape.
#[must_use]
pub fn as_json(thing: &ProvidedThing) -> serde_json::Value {
    serde_json::to_value(thing).expect("a generated type always serialises")
}
