//! What the provider counts and the structured lines it writes to standard
//! error (datum 0.15, section 21). A line names the provider, an event,
//! categories and counts; never a title, an executable name or anything else
//! a window says about the user's work (WR8).
//!
//! Parallel by intent to the macOS provider's lines and counters
//! (`products/provider-macos-windows/src/observability.rs`): the same event
//! names and shapes, so one reader serves both logs, kept per product until
//! the follow up item of T11's finding M3 moves both into a shared crate.
//! Change one, change the other.

use std::collections::BTreeMap;
use std::time::Duration;

use serde_json::{Map, Value, json};
use tfii_client::WaitEvent;
use tfii_protocol::generated::{FocusOutcome, ProviderStatus};

use crate::provider_values::PROVIDER_ID;

/// Counter categories besides the publishing rule's
/// ([`crate::publishing_rule::Unpublishable::category`]).
pub mod category {
    pub const RESYNCS: &str = "resyncs";
    pub const CHANGES_PUBLISHED: &str = "changes_published";
    /// A window's update held back by coalescing.
    pub const UPDATES_COALESCED: &str = "updates_coalesced";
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
    /// A focus answered `timed_out`.
    pub const FOCUS_TIMED_OUT: &str = "focus_timed_out";

    /// Categories worth a line the moment they change.
    pub const URGENT: [&str; 2] = [SIGNALS_LOST, FOCUS_TIMED_OUT];
    /// Categories that count ordinary work, never worth a line alone.
    pub const ROUTINE: [&str; 3] = [RESYNCS, CHANGES_PUBLISHED, UPDATES_COALESCED];
}

/// Counts by category, listed in one order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Counts {
    by_category: BTreeMap<&'static str, u64>,
}

impl Counts {
    /// Adds `amount` to `category`.
    pub fn add(&mut self, category: &'static str, amount: u64) {
        if amount == 0 {
            return;
        }
        let total = self.by_category.entry(category).or_default();
        *total = total.saturating_add(amount);
    }

    /// Adds one to `category`.
    pub fn bump(&mut self, category: &'static str) {
        self.add(category, 1);
    }

    #[must_use]
    pub fn get(&self, category: &str) -> u64 {
        self.by_category.get(category).copied().unwrap_or_default()
    }

    /// Whether these counts are worth a line, compared with those last
    /// written: an urgent category changed, or anything that is not routine.
    #[must_use]
    pub fn worth_a_line_since(&self, written: &Self) -> bool {
        let differs = |name: &&'static str| self.get(name) != written.get(name);
        if category::URGENT.iter().any(differs) {
            return true;
        }
        self.by_category
            .keys()
            .chain(written.by_category.keys())
            .filter(|name| !category::ROUTINE.contains(name))
            .any(differs)
    }

    /// The counts as one line.
    #[must_use]
    pub fn line(&self) -> String {
        let counts: Map<String, Value> = self
            .by_category
            .iter()
            .map(|(name, total)| ((*name).to_owned(), Value::from(*total)))
            .collect();
        provider_line("provider_counts", vec![("counts", Value::Object(counts))])
    }
}

/// One line: the event, the provider, then `fields` in order.
fn provider_line(event: &str, fields: Vec<(&str, Value)>) -> String {
    let mut line = Map::new();
    line.insert("event".to_owned(), Value::from(event));
    line.insert("provider".to_owned(), Value::from(PROVIDER_ID));
    for (name, value) in fields {
        line.insert(name.to_owned(), value);
    }
    Value::Object(line).to_string()
}

/// Written when the provider starts, with which platform limitations it
/// starts under, by category.
#[must_use]
pub fn started_line(limitations: &[&'static str]) -> String {
    provider_line(
        "provider_started",
        vec![("limitations", json!(limitations))],
    )
}

/// Written whenever the provider's status changes.
#[must_use]
pub fn status_line(status: &ProviderStatus) -> String {
    let (state, reason) = match status {
        ProviderStatus::Healthy => ("healthy", Value::Null),
        ProviderStatus::Degraded { reason, .. } => ("degraded", Value::from(reason.to_string())),
    };
    provider_line(
        "provider_status",
        vec![("state", Value::from(state)), ("reason", reason)],
    )
}

/// Written for each focus answered, by result and reason category.
#[must_use]
pub fn focus_line(outcome: &FocusOutcome) -> String {
    let (result, reason) = match outcome {
        FocusOutcome::Focused => ("focused", Value::Null),
        FocusOutcome::NotFound => ("not_found", Value::Null),
        FocusOutcome::Failed { reason, .. } => ("failed", Value::from(reason.to_string())),
    };
    provider_line(
        "provider_focus",
        vec![("result", Value::from(result)), ("reason", reason)],
    )
}

/// The line for a step of the wait for the daemon: once when it is not
/// listening at the start, with why and how long the provider will wait for
/// it, and once when the wait ends, with how, after how many connects and
/// how long.
#[must_use]
pub fn daemon_wait_line(event: &WaitEvent, give_up_after: Duration) -> String {
    match event {
        WaitEvent::Started(reason) => provider_line(
            "provider_waiting_for_daemon",
            vec![
                ("reason", Value::from(reason.category())),
                ("give_up_after_ms", Value::from(milliseconds(give_up_after))),
            ],
        ),
        WaitEvent::Ended(ended) => provider_line(
            "provider_daemon_wait_ended",
            vec![
                ("outcome", Value::from(ended.outcome.category())),
                ("attempts", Value::from(ended.attempts)),
                ("waited_ms", Value::from(milliseconds(ended.waited))),
            ],
        ),
    }
}

/// Written when the session ends, with its category.
#[must_use]
pub fn session_ended_line(category: &str) -> String {
    provider_line(
        "provider_session_ended",
        vec![("reason", Value::from(category))],
    )
}

/// Written when the provider cannot start, with its category.
#[must_use]
pub fn start_failed_line(category: &str) -> String {
    provider_line(
        "provider_start_failed",
        vec![("reason", Value::from(category))],
    )
}

fn milliseconds(duration: Duration) -> u64 {
    u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
}
