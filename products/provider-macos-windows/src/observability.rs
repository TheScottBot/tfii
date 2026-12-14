//! What the provider counts and the structured lines it writes (datum 0.15,
//! section 21). A line names the provider, categories and counts, never a
//! title, a bundle identifier or anything else a window says about the user's
//! work (section 21, WR8).

use std::collections::BTreeMap;
use std::time::Duration;

use tfii_client::WaitEnded;
use tfii_protocol::generated::{FocusOutcome, ProviderStatus};

use crate::provider_values::PROVIDER_ID;

/// Counter categories that are not an [`crate::publishing_rule::Unpublishable`]
/// reason.
pub mod category {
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
    /// A focus request answered while the focus queue was full.
    pub const FOCUS_QUEUE_FULL: &str = "focus_queue_full";
    /// Resyncs run, and changes published.
    pub const RESYNCS: &str = "resyncs";
    pub const CHANGES_PUBLISHED: &str = "changes_published";
    /// Window updates held back by coalescing, then published or dropped.
    pub const UPDATES_COALESCED: &str = "updates_coalesced";
    pub const FOCUS_TIMED_OUT: &str = "focus_timed_out";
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

    /// Categories that count ordinary work, never worth a line alone.
    pub const ROUTINE: [&str; 3] = [RESYNCS, CHANGES_PUBLISHED, UPDATES_COALESCED];
}

/// Counts by category. A `BTreeMap`, so lines list categories in one order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ProviderCounters {
    counts: BTreeMap<&'static str, u64>,
}

impl ProviderCounters {
    pub fn add(&mut self, category: &'static str) {
        self.add_many(category, 1);
    }

    /// Adds one to each category listed.
    pub fn add_each(&mut self, categories: Vec<&'static str>) {
        for category in categories {
            self.add(category);
        }
    }

    pub fn add_many(&mut self, category: &'static str, amount: u64) {
        if amount > 0 {
            let count = self.counts.entry(category).or_insert(0);
            *count = count.saturating_add(amount);
        }
    }

    #[must_use]
    pub fn count(&self, category: &str) -> u64 {
        self.counts.get(category).copied().unwrap_or(0)
    }

    /// Whether any count other than `ignored` differs from `earlier`, so the
    /// periodic resync alone writes no line.
    #[must_use]
    pub fn changed_apart_from(&self, earlier: &Self, ignored: &[&str]) -> bool {
        let without = |counters: &Self| {
            counters
                .counts
                .iter()
                .filter(|(name, _)| !ignored.contains(*name))
                .map(|(name, count)| (*name, *count))
                .collect::<Vec<_>>()
        };
        without(self) != without(earlier)
    }

    /// Whether any of `categories` differs from `earlier`.
    #[must_use]
    pub fn changed_in(&self, earlier: &Self, categories: &[&str]) -> bool {
        categories
            .iter()
            .any(|name| self.count(name) != earlier.count(name))
    }

    /// The counts as one structured line.
    #[must_use]
    pub fn line(&self) -> String {
        serde_json::json!({
            "event": "provider_counts",
            "provider": PROVIDER_ID,
            "counts": self.counts,
        })
        .to_string()
    }
}

/// The line written when the provider starts.
#[must_use]
pub fn started_line(accessibility_trusted: bool) -> String {
    serde_json::json!({
        "event": "provider_started",
        "provider": PROVIDER_ID,
        "accessibility_trusted": accessibility_trusted,
    })
    .to_string()
}

/// The line written whenever the provider's status changes, so a missing
/// permission is in the log as well as in the providers list (section 9).
#[must_use]
pub fn status_line(status: &ProviderStatus) -> String {
    let (state, reason) = match status {
        ProviderStatus::Healthy => ("healthy", None),
        ProviderStatus::Degraded { reason, .. } => ("degraded", Some(reason.to_string())),
    };
    serde_json::json!({
        "event": "provider_status",
        "provider": PROVIDER_ID,
        "state": state,
        "reason": reason,
    })
    .to_string()
}

/// The line written for each focus answered, by result and reason category.
#[must_use]
pub fn focus_line(outcome: &FocusOutcome) -> String {
    let (result, reason) = match outcome {
        FocusOutcome::Focused => ("focused", None),
        FocusOutcome::NotFound => ("not_found", None),
        FocusOutcome::Failed { reason, .. } => ("failed", Some(reason.to_string())),
    };
    serde_json::json!({
        "event": "provider_focus",
        "provider": PROVIDER_ID,
        "result": result,
        "reason": reason,
    })
    .to_string()
}

/// The line written once when the daemon is not listening at the start, with
/// why and how long the provider will wait for it. Each later attempt
/// writes nothing; [`daemon_wait_ended_line`] says how the wait ended.
#[must_use]
pub fn waiting_for_daemon_line(reason: &str, give_up_after: Duration) -> String {
    serde_json::json!({
        "event": "provider_waiting_for_daemon",
        "provider": PROVIDER_ID,
        "reason": reason,
        "give_up_after_ms": whole_milliseconds(give_up_after),
    })
    .to_string()
}

/// The line written once when a wait for the daemon that started ends, with
/// how it ended, how many connects it tried and how long it waited, so the
/// retries are counted as well as said (datum 0.15).
#[must_use]
pub fn daemon_wait_ended_line(ended: &WaitEnded) -> String {
    serde_json::json!({
        "event": "provider_daemon_wait_ended",
        "provider": PROVIDER_ID,
        "outcome": ended.outcome.category(),
        "attempts": ended.attempts,
        "waited_ms": whole_milliseconds(ended.waited),
    })
    .to_string()
}

/// A duration in whole milliseconds, the largest a line holds past that.
fn whole_milliseconds(duration: Duration) -> u64 {
    u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
}

/// The line written when the session ends, with its category.
#[must_use]
pub fn session_ended_line(category: &str) -> String {
    serde_json::json!({
        "event": "provider_session_ended",
        "provider": PROVIDER_ID,
        "reason": category,
    })
    .to_string()
}

/// The line written when the provider cannot listen for the request to
/// stop, so it would end without a goodbye.
#[must_use]
pub fn termination_unavailable_line() -> String {
    serde_json::json!({
        "event": "provider_termination_unavailable",
        "provider": PROVIDER_ID,
    })
    .to_string()
}

/// The line written when the provider cannot start, with its category.
#[must_use]
pub fn start_failed_line(category: &str) -> String {
    serde_json::json!({
        "event": "provider_start_failed",
        "provider": PROVIDER_ID,
        "reason": category,
    })
    .to_string()
}
