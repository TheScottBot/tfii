//! What the provider counts and the structured lines it writes (datum 0.15,
//! section 21). A line names the provider, categories and counts, never a
//! title, a bundle identifier or anything else a window says about the user's
//! work (section 21, WR8).
//!
//! The lines' event names and shapes, and the counts, are those every
//! provider shares (`tfii_provider_support::observability`), bound here to
//! this provider's identifier; the categories below and the rule for when
//! the counts are worth a line (`provider_session`) are this provider's.

use std::ops::{Deref, DerefMut};
use std::time::Duration;

use serde_json::Value;
use tfii_client::FailedWait;
use tfii_protocol::generated::{FocusOutcome, ProviderStatus};
use tfii_provider_support::observability::{CategoryCounts, ProviderLines};

use crate::provider_values::PROVIDER_ID;

/// This provider's lines.
pub const LINES: ProviderLines = ProviderLines::new(PROVIDER_ID);

/// Counter categories that are not an [`crate::publishing_rule::Unpublishable`]
/// reason.
pub mod category {
    // Resyncs, changes published, updates coalesced and focuses timed out,
    // and which of them are routine: the categories every provider counts.
    pub use tfii_provider_support::observability::category::*;

    /// A window past the per application read bound.
    pub const WINDOWS_PAST_APPLICATION_BOUND: &str = "windows_past_application_bound";
    /// A publishable window left unpublished because the published bound
    /// was reached.
    pub const WINDOWS_PAST_PUBLISHED_BOUND: &str = "windows_past_published_bound";
    /// A regular application past the tracked application bound.
    pub const APPLICATIONS_PAST_BOUND: &str = "applications_past_bound";
    /// Reading an application's windows failed, by reason.
    pub const READ_UNRESPONSIVE: &str = "read_failed_application_unresponsive";
    pub const READ_GONE: &str = "read_failed_application_gone";
    pub const READ_OTHER: &str = "read_failed_other";
    /// Starting to observe an application failed; retried at the next resync.
    pub const WATCH_FAILED: &str = "watch_failed";
    /// An application macOS stopped, or never started, letting the provider
    /// read while others may be read.
    pub const APPLICATIONS_REFUSED: &str = "applications_refused";
    /// macOS was asked for the permission.
    pub const PERMISSION_ASKED: &str = "permission_asked";
    /// A focus request answered while the focus queue was full.
    pub const FOCUS_QUEUE_FULL: &str = "focus_queue_full";
    pub const OUTGOING_QUEUE_FULL: &str = "outgoing_queue_full";
    pub const MESSAGING_TIMEOUT_UNSET: &str = "messaging_timeout_unset";
    /// Focus requests the client's reader dropped before the session could
    /// take them (`ConnectionCounters::dropped_requests`).
    pub const FOCUS_REQUESTS_DROPPED: &str = "focus_requests_dropped";

    /// Categories worth a line the moment they change, rather than at the
    /// next resync: each means a request or the session was given up.
    pub const URGENT: [&str; 4] = [
        FOCUS_QUEUE_FULL,
        FOCUS_REQUESTS_DROPPED,
        FOCUS_TIMED_OUT,
        OUTGOING_QUEUE_FULL,
    ];
}

/// Counts by category: the shared counts, with this provider's names for
/// adding one and for the line.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ProviderCounters(CategoryCounts);

impl ProviderCounters {
    pub fn add(&mut self, category: &'static str) {
        self.0.bump(category);
    }

    /// The counts as one structured line.
    #[must_use]
    pub fn line(&self) -> String {
        LINES.counts(&self.0)
    }
}

impl Deref for ProviderCounters {
    type Target = CategoryCounts;

    fn deref(&self) -> &CategoryCounts {
        &self.0
    }
}

impl DerefMut for ProviderCounters {
    fn deref_mut(&mut self) -> &mut CategoryCounts {
        &mut self.0
    }
}

/// The line written when the provider starts.
#[must_use]
pub fn started_line(accessibility_trusted: bool) -> String {
    LINES.started(vec![(
        "accessibility_trusted",
        Value::from(accessibility_trusted),
    )])
}

/// The line written whenever the provider's status changes, so a missing
/// permission is in the log as well as in the providers list (section 9).
#[must_use]
pub fn status_line(status: &ProviderStatus) -> String {
    LINES.status(status)
}

/// The line written for each focus answered, by result and reason category.
#[must_use]
pub fn focus_line(outcome: &FocusOutcome) -> String {
    LINES.focus(outcome)
}

/// What writes the lines of a wait for the daemon at the start that ended with
/// none: that it waited and why, and how it ended. Any other wait writes
/// nothing.
pub fn write_failed_daemon_wait(
    give_up_after: Duration,
    write_line: impl FnMut(String),
) -> impl FnOnce(FailedWait) {
    LINES.write_failed_daemon_wait(give_up_after, write_line)
}

/// The line written when the session ends, with its category.
#[must_use]
pub fn session_ended_line(category: &str) -> String {
    LINES.session_ended(category)
}

/// The line written when the provider cannot listen for the request to
/// stop, so it would end without a goodbye.
#[must_use]
pub fn termination_unavailable_line() -> String {
    LINES.termination_unavailable()
}

/// The line written when the provider cannot start, with its category.
#[must_use]
pub fn start_failed_line(category: &str) -> String {
    LINES.start_failed(category)
}
