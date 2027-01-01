//! What the provider counts and the structured lines it writes to standard
//! error (datum 0.15, section 21). A line names the provider, an event,
//! categories and counts; never a title, an executable name or anything else
//! a window says about the user's work (WR8).
//!
//! The lines' event names and shapes, and the counts, are those every
//! provider shares (`tfii_provider_support::observability`), so one reader
//! serves every provider's log, bound here to this provider's identifier;
//! the categories below and the rule for when the counts are worth a line
//! are this provider's.

use std::ops::{Deref, DerefMut};
use std::time::Duration;

use serde_json::json;
use tfii_client::FailedWait;
use tfii_protocol::generated::{FocusOutcome, ProviderStatus};
use tfii_provider_support::observability::{CategoryCounts, ProviderLines};

use crate::provider_values::PROVIDER_ID;

/// Counter categories besides the publishing rule's
/// ([`crate::publishing_rule::Unpublishable::category`]).
pub mod category {
    // Resyncs, changes published, updates coalesced and focuses timed out,
    // and which of them are routine: the categories every provider counts.
    pub use tfii_provider_support::observability::category::*;

    /// Top level windows past the tracked bound in one enumeration.
    pub const WINDOWS_PAST_TRACKED_BOUND: &str = "windows_past_tracked_bound";
    /// Publishable windows left out because the published bound was reached.
    pub const WINDOWS_PAST_PUBLISHED_BOUND: &str = "windows_past_published_bound";
    /// More windows signalled than wait to be read; everything was read.
    pub const SIGNALS_PAST_BOUND: &str = "signals_past_bound";
    /// The event hook's channel was full and dropped signals.
    pub const SIGNALS_LOST: &str = "signals_lost";
    /// A Store application's frame whose hosted process was never seen,
    /// credited to the frame's own process.
    pub const FRAME_HOST_UNRESOLVED: &str = "frame_host_unresolved";
    /// A handle seen again under another process: a different window.
    pub const WINDOW_HANDLE_REUSED: &str = "window_handle_reused";
    /// `SetForegroundWindow` returned false; the focus is still confirmed by
    /// observing, never by this alone.
    pub const FOREGROUND_REQUEST_REFUSED: &str = "foreground_request_refused";

    /// Focus requests the client's reader dropped before the session could
    /// take them (`ConnectionCounters::dropped_requests`).
    pub const FOCUS_REQUESTS_DROPPED: &str = "focus_requests_dropped";

    /// Categories worth a line the moment they change.
    pub const URGENT: [&str; 3] = [SIGNALS_LOST, FOCUS_TIMED_OUT, FOCUS_REQUESTS_DROPPED];
}

/// Counts by category, listed in one order: the shared counts, with this
/// provider's names and its rule for when they are worth a line.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Counts(CategoryCounts);

impl Counts {
    /// Adds `amount` to `category`.
    pub fn add(&mut self, category: &'static str, amount: u64) {
        self.0.add_many(category, amount);
    }

    #[must_use]
    pub fn get(&self, category: &str) -> u64 {
        self.0.count(category)
    }

    /// Whether these counts are worth a line, compared with those last
    /// written: an urgent category changed, or anything that is not routine.
    #[must_use]
    pub fn worth_a_line_since(&self, written: &Self) -> bool {
        self.0.changed_in(&written.0, &category::URGENT)
            || self.0.changed_apart_from(&written.0, &category::ROUTINE)
    }

    /// The counts as one line.
    #[must_use]
    pub fn line(&self) -> String {
        LINES.counts(&self.0)
    }
}

impl Deref for Counts {
    type Target = CategoryCounts;

    fn deref(&self) -> &CategoryCounts {
        &self.0
    }
}

impl DerefMut for Counts {
    fn deref_mut(&mut self) -> &mut CategoryCounts {
        &mut self.0
    }
}

/// This provider's lines.
pub const LINES: ProviderLines = ProviderLines::new(PROVIDER_ID);

/// Written when the provider starts, with which platform limitations it
/// starts under, by category.
#[must_use]
pub fn started_line(limitations: &[&'static str]) -> String {
    LINES.started(vec![("limitations", json!(limitations))])
}

/// Written whenever the provider's status changes.
#[must_use]
pub fn status_line(status: &ProviderStatus) -> String {
    LINES.status(status)
}

/// Written for each focus answered, by result and reason category.
#[must_use]
pub fn focus_line(outcome: &FocusOutcome) -> String {
    LINES.focus(outcome)
}

/// What writes the lines of a wait for the daemon at the start that ended with
/// none: that it waited and why, and how it ended. Any other wait writes nothing.
pub fn write_failed_daemon_wait(
    give_up_after: Duration,
    write_line: impl FnMut(String),
) -> impl FnOnce(FailedWait) {
    LINES.write_failed_daemon_wait(give_up_after, write_line)
}

/// Written when the session ends, with its category.
#[must_use]
pub fn session_ended_line(category: &str) -> String {
    LINES.session_ended(category)
}

/// Written when the provider cannot start, with its category.
#[must_use]
pub fn start_failed_line(category: &str) -> String {
    LINES.start_failed(category)
}
