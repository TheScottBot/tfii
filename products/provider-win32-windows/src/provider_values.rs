//! Every value the provider is built around, held once (datum 0.7). Values
//! marked open wait for the reruns of experiments 9 and 10; the rest are
//! as Appendix A gives them, accepted by the author in revision 28.

use std::time::Duration;

use tfii_client::DaemonWait;

/// The provider id. The daemon's owned provider table names the same id as a
/// single instance provider (`products/tfiid/src/lib.rs`, section 15); the
/// two are written separately because products may not depend on each other
/// (Module B), and the daemon's table is the authority.
pub const PROVIDER_ID: &str = "win32-windows";

/// How the provider is shown in the providers list.
pub const PROVIDER_DISPLAY_NAME: &str = "Windows windows";

/// The session's instance label: one session per user, so it names the
/// platform.
pub const INSTANCE_LABEL: &str = "Windows";

/// The one kind this provider offers (section 4), with session continuity: a
/// window handle means nothing after a restart.
pub const WINDOW_KIND: &str = "win32.window";

/// How context lines name the kind.
pub const WINDOW_KIND_DISPLAY_NAME: &str = "Window";

/// The window class of the frame `ApplicationFrameHost.exe` draws around a
/// Store application (section 9).
pub const APPLICATION_FRAME_CLASS: &str = "ApplicationFrameWindow";

/// The window class of a Store application's core window, inside its frame.
pub const CORE_WINDOW_CLASS: &str = "Windows.UI.Core.CoreWindow";

/// The file names of tfii's own executables on Windows, whose windows are
/// never published (section 9: "not one of tfii's own windows"), compared
/// without regard to ASCII case, as Windows compares file names. The names
/// are the workspace's binary names; the Windows panel's is `tfii-panel`
/// until WE12 and WE13 name it otherwise.
pub const TFII_EXECUTABLES: [&str; 5] = [
    "tfii.exe",
    "tfiid.exe",
    "tfii-panel.exe",
    "tfii-provider-win32-windows.exe",
    "tfii-browser-native-host.exe",
];

/// The executables of web browsers, whose windows are published
/// without their titles, compared without regard to ASCII case. A browser
/// titles its window after the page in front, and nothing on the window tells
/// a private one, or a page of a host excluded in the configuration, from any
/// other. The browser bridge knows both, so it alone supplies page titles.
/// A browser not listed here is published with its titles. A web page
/// installed as an app runs as its browser's executable, so it is withheld too.
pub const BROWSER_EXECUTABLES: &[&str] = &[
    "arc.exe",
    "basilisk.exe",
    "brave.exe",
    "chrome.exe",
    "chromium.exe",
    "comet.exe",
    "duckduckgo.exe",
    "firefox.exe",
    "floorp.exe",
    "iexplore.exe",
    "librewolf.exe",
    "min.exe",
    "msedge.exe",
    "mullvadbrowser.exe",
    "opera.exe",
    "palemoon.exe",
    "seamonkey.exe",
    "thorium.exe",
    "vivaldi.exe",
    "waterfox.exe",
    "zen.exe",
];

/// The metadata entry that says whether a window is minimised; not
/// searchable, since it is context rather than something to match.
pub const MINIMISED_ENTRY: &str = "minimised";
pub const MINIMISED_YES: &str = "yes";
pub const MINIMISED_NO: &str = "no";

/// How long the provider waits and how often it looks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProviderTimings {
    /// At most one update per window per interval (section 9). Open, as the
    /// macOS provider's (Appendix A, title change coalescing interval): one
    /// second, so a window retitled many times a second is reindexed once a
    /// second and its latest title is never more than a second late.
    pub coalescing_interval: Duration,
    /// The periodic full read behind the event hook (section 9; Appendix A,
    /// Windows: periodic resync interval, accepted in revision 28): 30
    /// seconds, the interval Appendix A gives until a provider can be told
    /// the panel is open, when it becomes 5 seconds. Experiment 9's longest
    /// silence between events was under 30 seconds.
    pub resync_interval: Duration,
    /// How long after a window's first signal it is read, so a burst of
    /// events for one window, as a page loading retitles its browser window,
    /// is one read.
    pub signal_settle: Duration,
    /// How long a focus waits, at most, for the window to be in front and
    /// not minimised before it is reported as failed (section 9: a short
    /// bounded wait; Appendix A, Windows: the focus success check's wait,
    /// accepted in revision 28): 300 milliseconds, inside the daemon's
    /// two second focus timeout; experiment 10 waited 500.
    pub focus_confirmation: Duration,
    /// How often a focus looks again while it waits.
    pub focus_poll: Duration,
}

impl ProviderTimings {
    pub const STANDARD: Self = Self {
        coalescing_interval: Duration::from_secs(1),
        resync_interval: Duration::from_secs(30),
        signal_settle: Duration::from_millis(100),
        focus_confirmation: Duration::from_millis(300),
        focus_poll: Duration::from_millis(25),
    };
}

/// How much the provider holds, so no application can make it grow without
/// limit (datum 0.10). Anything past a bound is left unpublished and counted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProviderBounds {
    /// Top level windows read in one enumeration. A desktop has a few hundred,
    /// most of them hidden.
    pub maximum_tracked_windows: usize,
    /// Windows published at once, below the daemon's bound on Things per
    /// session, so the registry never refuses this provider's Things.
    pub maximum_published_windows: usize,
    /// Windows waiting to be read after a signal. Past it the provider reads
    /// everything instead.
    pub maximum_waiting_signals: usize,
}

impl ProviderBounds {
    pub const STANDARD: Self = Self {
        maximum_tracked_windows: 4_096,
        maximum_published_windows: 2_000,
        maximum_waiting_signals: 1_024,
    };
}

/// How long after a focus request arrives its answer must be sent: the
/// daemon's focus timeout of two seconds (Appendix A) less a margin for the
/// answer to reach it.
pub const FOCUS_ANSWER_BUDGET: Duration = Duration::from_millis(1_800);

/// The least time a focus needs before its answer is due to be worth
/// starting: one look at the window after asking for the foreground.
pub const FOCUS_START_MARGIN: Duration = Duration::from_millis(50);

/// Signals waiting between the event hook's thread and the session loop.
/// Past it a signal is dropped and [`crate::window_system::PlatformSignal::
/// SignalsLost`] makes the provider read everything.
pub const SIGNAL_CHANNEL_BOUND: usize = 1_024;

/// How long the provider waits for a daemon not yet listening at its start
/// (TRANSPORT.md). The daemon and the provider are both started at logon
/// (WD19, open: a per user scheduled task each), so the provider can try
/// before the daemon listens. Task Scheduler restarts a failed task no
/// sooner than a minute later, so without the wait a lost race would cost a
/// minute at every logon.
///
/// - First pause, 50 milliseconds, doubling to at most 1 second: the daemon
///   listens within milliseconds of starting, and the provider tries no
///   more than once a second while a slow logon goes on.
/// - Giving up after 30 seconds: past that the daemon is not coming, and the
///   session ends `daemon_unreachable`, logged, for the task's restart.
pub const DAEMON_WAIT: DaemonWait = DaemonWait {
    first_pause: Duration::from_millis(50),
    longest_pause: Duration::from_secs(1),
    give_up_after: Duration::from_secs(30),
};
