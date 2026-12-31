//! Every value the provider is built around, held once (datum 0.7). Values
//! marked open are proposals awaiting the author (Appendix A).

use std::ffi::OsString;
use std::time::Duration;

use tfii_client::DaemonWait;

/// The provider id. The daemon's owned provider table names the same id as a
/// single instance provider (`products/tfiid/src/lib.rs`, section 15). The
/// two are written separately on purpose: products may not depend on each
/// other (Module B), and the daemon never learns which providers it owns from
/// a hello, so the daemon's table is the authority and this value must match
/// it.
pub const PROVIDER_ID: &str = "macos-windows";

/// The option with which the provider asks macOS for its permission once a
/// run, if it has none. Only the installed `LaunchAgent` passes it
/// (`packaging/macos/packaging-library.sh`), so no test, and nobody running
/// the program by hand, meets macOS's dialog.
pub const ASK_FOR_PERMISSION_OPTION: &str = "--ask-for-permission";

/// Whether the arguments the program was started with tell it to ask.
pub fn told_to_ask_for_permission(arguments: impl IntoIterator<Item = OsString>) -> bool {
    arguments
        .into_iter()
        .any(|argument| argument == ASK_FOR_PERMISSION_OPTION)
}

/// How the provider is shown in the providers list.
pub const PROVIDER_DISPLAY_NAME: &str = "macOS windows";

/// The session's instance label. There is one session per user (single
/// instance), so it names the platform rather than a browser or profile.
pub const INSTANCE_LABEL: &str = "macOS";

/// The one kind this provider offers (section 4). Session continuity: a
/// window has no identity the provider could re-establish after a restart.
pub const WINDOW_KIND: &str = "macos.window";

/// How context lines name the kind.
pub const WINDOW_KIND_DISPLAY_NAME: &str = "Window";

/// The subrole of an ordinary document or application window. Section 9
/// publishes only these, with a title, and titled windows that report
/// themselves minimised whatever their subrole: experiment 1 found Finder
/// reporting an untitled window of another subrole, which is not a window a
/// user would search for, and experiment 16 a minimised Firefox window
/// reporting `AXDialog` (T7a).
pub const STANDARD_WINDOW_SUBROLE: &str = "AXStandardWindow";

/// The bundle identifiers of web browsers, whose windows are published
/// without their titles, compared without regard to ASCII case. A browser
/// titles its window after the page in front, and nothing on the window tells
/// a private one, or a page of a host excluded in the configuration, from any
/// other. The browser bridge knows both, so it alone supplies page titles.
/// A browser not listed here is published with its titles.
pub const BROWSER_BUNDLE_IDENTIFIERS: &[&str] = &[
    "ai.perplexity.comet",
    "app.zen-browser.zen",
    "com.alohabrowser.alohabrowser",
    "com.apple.Safari",
    "com.apple.SafariTechnologyPreview",
    "com.avast.browser",
    "com.bookry.wavebox",
    "com.brave.Browser",
    "com.brave.Browser.beta",
    "com.brave.Browser.nightly",
    "com.browseros.BrowserOS",
    "com.duckduckgo.macos.browser",
    "com.duckduckgo.mobile.ios",
    "com.electron.min",
    "com.google.Chrome",
    "com.google.Chrome.beta",
    "com.google.Chrome.canary",
    "com.google.Chrome.dev",
    "com.google.chrome.for.testing",
    "com.hiddenreflex.Epic",
    "com.kagi.kagimacOS",
    "com.microsoft.edgemac",
    "com.microsoft.edgemac.Beta",
    "com.microsoft.edgemac.Canary",
    "com.microsoft.edgemac.Dev",
    "com.naver.Whale",
    "com.openai.atlas",
    "com.openai.atlas.web",
    "com.operasoftware.Opera",
    "com.operasoftware.OperaAir",
    "com.operasoftware.OperaDeveloper",
    "com.operasoftware.OperaGX",
    "com.operasoftware.OperaNext",
    "com.sigmaos.sigmaos.macos",
    "com.vivaldi.Vivaldi",
    "com.vivaldi.Vivaldi.snapshot",
    "company.thebrowser.Browser",
    "company.thebrowser.dia",
    "de.icab.iCab",
    "io.gitlab.librewolf-community.librewolf",
    "io.ungoogled-software.ungoogled-chromium",
    "net.imput.helium",
    "net.librewolf.librewolf",
    "net.mullvad.mullvadbrowser",
    "net.waterfox.waterfox",
    "one.ablaze.floorp",
    "org.chromium.Chromium",
    "org.ladybird.Ladybird",
    "org.mozilla.com.zen.browser",
    "org.mozilla.firefox",
    "org.mozilla.firefoxdeveloperedition",
    "org.mozilla.nightly",
    "org.mozilla.pale moon",
    "org.mozilla.seamonkey",
    "org.torproject.torbrowser",
    "org.torproject.torbrowseralpha",
    "ru.yandex.desktop.yandex-browser",
];

/// The metadata entry that says whether a window is minimised. Not searchable:
/// it is context for the user, not something to match a query against.
pub const MINIMISED_METADATA_NAME: &str = "minimised";

/// The values of [`MINIMISED_METADATA_NAME`].
pub const MINIMISED_VALUE: &str = "yes";
pub const NOT_MINIMISED_VALUE: &str = "no";

/// How long the provider waits and how often it looks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProviderTimings {
    /// At most one update per window per interval (section 9). Open for the
    /// author (Appendix A, title change coalescing interval). One second:
    /// experiment 1 saw two applications retitle windows dozens of times a
    /// minute, and a title shown a second late in the panel still finds the
    /// window, while publishing every change would reindex it on each one.
    pub coalescing_interval: Duration,
    /// The periodic resync that catches whatever the observers missed
    /// (section 9), and when a revoked or newly granted permission is noticed.
    /// Fifteen seconds: Apple promises no delivery of accessibility
    /// notifications (Plan record, section 5), and experiment 1 saw no window
    /// created or destroyed notification at all, so a closed window may wait
    /// this long to disappear; reading every window of a dozen applications
    /// takes tens of milliseconds, so the idle cost stays small.
    pub resync_interval: Duration,
    /// How long after an observer's signal the application's windows are read.
    /// A burst of notifications, such as a web page retitling its window as
    /// it loads, becomes one read rather than one per notification.
    pub signal_settle: Duration,
    /// How long focusing waits for the application to become active before
    /// reporting it was not activated (section 9, WF8). Experiment 2 saw
    /// activation every time, within the Space switch animation.
    pub activation_wait: Duration,
    /// How long one Accessibility message to an application may take before
    /// it is treated as unresponsive. Set once for the whole process, through
    /// the system wide element, as the SDK's `AXUIElement.h` describes. The
    /// header does not state the default, so it is not relied on: without a
    /// known bound one hung application could hold up every read and focus.
    pub messaging_timeout: Duration,
}

/// The Accessibility messages a focus sends its application before
/// activating it: unminimising, the raise action, and making the window main.
/// The start margin is counted from this, so the two cannot drift apart.
pub const MESSAGES_BEFORE_ACTIVATION: u32 = MESSAGES_TO_UNMINIMISE + MESSAGES_TO_RAISE;

/// The Accessibility messages unminimising a window sends: one, setting its
/// minimised attribute.
pub const MESSAGES_TO_UNMINIMISE: u32 = 1;

/// The Accessibility messages raising a window sends: the raise action, then
/// making the window main. A focus sends them only while the messaging
/// timeout for each is left before its deadline.
pub const MESSAGES_TO_RAISE: u32 = 2;

impl ProviderTimings {
    pub const STANDARD: Self = Self {
        coalescing_interval: Duration::from_secs(1),
        resync_interval: Duration::from_secs(15),
        signal_settle: Duration::from_millis(100),
        activation_wait: Duration::from_millis(500),
        messaging_timeout: Duration::from_millis(400),
    };

    /// The longest a focus can take: its messages before activation, then
    /// the wait for activation. It must stay inside the daemon's focus
    /// timeout, or the consumer would see `timed_out` where the provider had
    /// a real reason to give.
    #[must_use]
    pub fn longest_focus(&self) -> Duration {
        self.focus_start_margin() + self.activation_wait
    }

    /// The least time a focus needs left before its deadline to start: each
    /// of its [`MESSAGES_BEFORE_ACTIVATION`] may take the messaging timeout.
    /// The activation wait is cut short to fit what remains.
    #[must_use]
    pub fn focus_start_margin(&self) -> Duration {
        self.messaging_timeout * MESSAGES_BEFORE_ACTIVATION
    }
}

/// How many times in a row an application's read may be given up for a
/// focus before its next read runs to its end whatever waits. Without a
/// bound, focuses arriving faster than one slow application's whole read
/// would leave its windows unread for ever; a focus waiting behind the read
/// is still answered by its deadline, by the session.
pub const READS_GIVEN_UP_BEFORE_FINISHING: u32 = 2;

/// How much the provider holds, so no application can make it grow without
/// limit (datum 0.10). Anything past a bound is left unpublished and counted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProviderBounds {
    /// Regular applications tracked at once.
    pub maximum_applications: usize,
    /// Windows read from one application.
    pub maximum_windows_per_application: usize,
    /// Windows published at once. Below the daemon's proposed bound of 5,000
    /// Things per session (`DaemonBounds::PROPOSED`), so the registry never
    /// has to refuse this provider's Things.
    pub maximum_published_windows: usize,
}

impl ProviderBounds {
    pub const STANDARD: Self = Self {
        maximum_applications: 256,
        maximum_windows_per_application: 256,
        maximum_published_windows: 2_000,
    };
}

/// How long after a focus request arrives its answer must be sent: the
/// daemon's focus timeout less a margin for the answer to reach it. A focus
/// that cannot start in time is answered `timed_out` and never performed,
/// and one still waiting at this deadline is answered so by the session.
pub const FOCUS_ANSWER_BUDGET: Duration = Duration::from_millis(1_800);

/// Focus requests waiting for the provider's thread. The daemon routes one
/// focus at a time per user action, so a handful is ample; past it a request
/// is answered as failed at once rather than dropped.
pub const FOCUS_QUEUE_BOUND: usize = 16;

/// Messages waiting to be sent to the daemon. The provider's thread never
/// waits for room: when the queue is full the daemon has stopped reading, so
/// the session ends, counted and logged, and `launchd` starts the provider
/// afresh.
pub const OUTGOING_QUEUE_BOUND: usize = 64;

/// How long the provider waits for a daemon not yet listening at its start
/// (TRANSPORT.md, section 3). `launchd` starts the daemon's and the
/// provider's `LaunchAgent`s together at login, so the provider can try to
/// connect before the daemon is listening; without the wait it would end at
/// once and be started again only after `launchd`'s ten second restart
/// throttle.
///
/// The daemon is met by the change its socket makes to its directory, not by
/// these times, which are only what stands behind that:
///
/// - A look every 5 seconds, for a change that was never told, and for a
///   connect refused because a running daemon's listen queue is full, which
///   changes nothing on the disk.
/// - Giving up after 30 seconds: longer than two of `launchd`'s ten second
///   restart throttles, so a daemon that ended and is restarted by `launchd`
///   at the same time as the provider is met within one wait; past that the
///   daemon is not coming, and the session ends `daemon_unreachable`, logged,
///   for `launchd` to start the provider afresh.
pub const DAEMON_WAIT: DaemonWait = DaemonWait {
    first_pause: SAFETY_CHECK,
    longest_pause: SAFETY_CHECK,
    give_up_after: Duration::from_secs(30),
};

/// The pause of [`DAEMON_WAIT`], the same each time.
const SAFETY_CHECK: Duration = Duration::from_secs(5);
