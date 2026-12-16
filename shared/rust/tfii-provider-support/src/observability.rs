//! The structured lines a window provider writes and the counts it keeps
//! (datum 0.15, section 21). A line names the provider, an event, categories
//! and counts; never a title, an application or anything else a window says
//! about the user's work (section 21, WR8). Every provider writes the same
//! event names and shapes, so one reader serves every provider's log.
//!
//! Each provider binds its own identifier once, in a [`ProviderLines`], and
//! keeps its own counter categories and its own rule for when the counts are
//! worth a line.

use std::collections::BTreeMap;
use std::time::Duration;

use serde_json::{Map, Value};
use tfii_client::{WaitEnded, WaitEvent};
use tfii_protocol::generated::{FocusOutcome, ProviderStatus};

/// The event names, one per kind of line.
pub mod event {
    pub const STARTED: &str = "provider_started";
    pub const STATUS: &str = "provider_status";
    pub const FOCUS: &str = "provider_focus";
    pub const COUNTS: &str = "provider_counts";
    pub const WAITING_FOR_DAEMON: &str = "provider_waiting_for_daemon";
    pub const DAEMON_WAIT_ENDED: &str = "provider_daemon_wait_ended";
    pub const SESSION_ENDED: &str = "provider_session_ended";
    pub const TERMINATION_UNAVAILABLE: &str = "provider_termination_unavailable";
    pub const START_FAILED: &str = "provider_start_failed";
}

/// Counter categories every provider counts.
pub mod category {
    /// Resyncs run.
    pub const RESYNCS: &str = "resyncs";
    /// Changes published.
    pub const CHANGES_PUBLISHED: &str = "changes_published";
    /// Window updates held back by coalescing.
    pub const UPDATES_COALESCED: &str = "updates_coalesced";
    /// A focus answered `timed_out`.
    pub const FOCUS_TIMED_OUT: &str = "focus_timed_out";

    /// Categories that count ordinary work, never worth a line alone.
    pub const ROUTINE: [&str; 3] = [RESYNCS, CHANGES_PUBLISHED, UPDATES_COALESCED];
}

/// Counts by category. A `BTreeMap`, so lines list categories in one order.
/// A category is present only once something was counted in it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CategoryCounts {
    counts: BTreeMap<&'static str, u64>,
}

impl CategoryCounts {
    /// Adds one to `category`.
    pub fn bump(&mut self, category: &'static str) {
        self.add_many(category, 1);
    }

    /// Adds one to each category listed.
    pub fn add_each(&mut self, categories: impl IntoIterator<Item = &'static str>) {
        for category in categories {
            self.bump(category);
        }
    }

    /// Adds `amount` to `category`; nothing for none.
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

    /// Whether any count other than `ignored` differs from `earlier`.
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
}

/// The lines of one provider, each naming it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProviderLines {
    provider: &'static str,
}

impl ProviderLines {
    #[must_use]
    pub const fn new(provider: &'static str) -> Self {
        Self { provider }
    }

    /// One line: the event, the provider, then `fields` in order.
    #[must_use]
    pub fn line(self, event: &str, fields: Vec<(&str, Value)>) -> String {
        let mut line = Map::new();
        line.insert("event".to_owned(), Value::from(event));
        line.insert("provider".to_owned(), Value::from(self.provider));
        for (name, value) in fields {
            line.insert(name.to_owned(), value);
        }
        Value::Object(line).to_string()
    }

    /// Written when the provider starts, with what its platform starts it
    /// under: the macOS provider whether it is trusted for Accessibility,
    /// the Windows provider its limitations by category.
    #[must_use]
    pub fn started(self, platform_fields: Vec<(&str, Value)>) -> String {
        self.line(event::STARTED, platform_fields)
    }

    /// Written whenever the provider's status changes, so a missing
    /// permission is in the log as well as in the providers list (section 9).
    #[must_use]
    pub fn status(self, status: &ProviderStatus) -> String {
        let (state, reason) = match status {
            ProviderStatus::Healthy => ("healthy", Value::Null),
            ProviderStatus::Degraded { reason, .. } => {
                ("degraded", Value::from(reason.to_string()))
            }
        };
        self.line(
            event::STATUS,
            vec![("state", Value::from(state)), ("reason", reason)],
        )
    }

    /// Written for each focus answered, by result and reason category.
    #[must_use]
    pub fn focus(self, outcome: &FocusOutcome) -> String {
        let (result, reason) = match outcome {
            FocusOutcome::Focused => ("focused", Value::Null),
            FocusOutcome::NotFound => ("not_found", Value::Null),
            FocusOutcome::Failed { reason, .. } => ("failed", Value::from(reason.to_string())),
        };
        self.line(
            event::FOCUS,
            vec![("result", Value::from(result)), ("reason", reason)],
        )
    }

    /// The counts as one line.
    #[must_use]
    pub fn counts(self, counts: &CategoryCounts) -> String {
        let by_category: Map<String, Value> = counts
            .counts
            .iter()
            .map(|(name, total)| ((*name).to_owned(), Value::from(*total)))
            .collect();
        self.line(event::COUNTS, vec![("counts", Value::Object(by_category))])
    }

    /// Written once when the daemon is not listening at the start, with why
    /// and how long the provider will wait for it. Each later attempt writes
    /// nothing; [`Self::daemon_wait_ended`] says how the wait ended.
    #[must_use]
    pub fn waiting_for_daemon(self, reason: &str, give_up_after: Duration) -> String {
        self.line(
            event::WAITING_FOR_DAEMON,
            vec![
                ("reason", Value::from(reason)),
                (
                    "give_up_after_ms",
                    Value::from(whole_milliseconds(give_up_after)),
                ),
            ],
        )
    }

    /// Written once when a wait for the daemon that started ends, with how it
    /// ended, how many connects it tried and how long it waited, so the
    /// retries are counted as well as said (datum 0.15).
    #[must_use]
    pub fn daemon_wait_ended(self, ended: &WaitEnded) -> String {
        self.line(
            event::DAEMON_WAIT_ENDED,
            vec![
                ("outcome", Value::from(ended.outcome.category())),
                ("attempts", Value::from(ended.attempts)),
                ("waited_ms", Value::from(whole_milliseconds(ended.waited))),
            ],
        )
    }

    /// The line for either step of the wait for the daemon.
    #[must_use]
    pub fn daemon_wait(self, wait_event: &WaitEvent, give_up_after: Duration) -> String {
        match wait_event {
            WaitEvent::Started(reason) => self.waiting_for_daemon(reason.category(), give_up_after),
            WaitEvent::Ended(ended) => self.daemon_wait_ended(ended),
        }
    }

    /// Written when the session ends, with its category.
    #[must_use]
    pub fn session_ended(self, category: &str) -> String {
        self.line(
            event::SESSION_ENDED,
            vec![("reason", Value::from(category))],
        )
    }

    /// Written when the provider cannot listen for the request to stop, so
    /// it would end without a goodbye.
    #[must_use]
    pub fn termination_unavailable(self) -> String {
        self.line(event::TERMINATION_UNAVAILABLE, Vec::new())
    }

    /// Written when the provider cannot start, with its category.
    #[must_use]
    pub fn start_failed(self, category: &str) -> String {
        self.line(event::START_FAILED, vec![("reason", Value::from(category))])
    }
}

/// A duration in whole milliseconds, the largest a line holds past that.
fn whole_milliseconds(duration: Duration) -> u64 {
    u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use serde_json::Value;
    use tfii_client::{NotYetListening, WaitEnded, WaitEvent, WaitOutcome};
    use tfii_protocol::generated::{DegradedReason, FocusFailure, FocusOutcome, ProviderStatus};

    use super::{CategoryCounts, ProviderLines, category};

    const LINES: ProviderLines = ProviderLines::new("org.example.windows");

    #[test]
    fn each_line_has_its_event_name_and_shape_byte_for_byte() {
        let expected = [
            (
                LINES.started(vec![("accessibility_trusted", Value::from(false))]),
                r#"{"accessibility_trusted":false,"event":"provider_started","provider":"org.example.windows"}"#,
            ),
            (
                LINES.started(vec![(
                    "limitations",
                    serde_json::json!(["no_virtual_desktops"]),
                )]),
                r#"{"event":"provider_started","limitations":["no_virtual_desktops"],"provider":"org.example.windows"}"#,
            ),
            (
                LINES.status(&ProviderStatus::Healthy),
                r#"{"event":"provider_status","provider":"org.example.windows","reason":null,"state":"healthy"}"#,
            ),
            (
                LINES.status(&ProviderStatus::Degraded {
                    detail: None,
                    reason: DegradedReason::PermissionMissing,
                }),
                r#"{"event":"provider_status","provider":"org.example.windows","reason":"permission_missing","state":"degraded"}"#,
            ),
            (
                LINES.focus(&FocusOutcome::Focused),
                r#"{"event":"provider_focus","provider":"org.example.windows","reason":null,"result":"focused"}"#,
            ),
            (
                LINES.focus(&FocusOutcome::NotFound),
                r#"{"event":"provider_focus","provider":"org.example.windows","reason":null,"result":"not_found"}"#,
            ),
            (
                LINES.focus(&FocusOutcome::Failed {
                    detail: None,
                    reason: FocusFailure::TimedOut,
                }),
                r#"{"event":"provider_focus","provider":"org.example.windows","reason":"timed_out","result":"failed"}"#,
            ),
            (
                LINES.session_ended("terminated"),
                r#"{"event":"provider_session_ended","provider":"org.example.windows","reason":"terminated"}"#,
            ),
            (
                LINES.termination_unavailable(),
                r#"{"event":"provider_termination_unavailable","provider":"org.example.windows"}"#,
            ),
            (
                LINES.start_failed("endpoint_unknown"),
                r#"{"event":"provider_start_failed","provider":"org.example.windows","reason":"endpoint_unknown"}"#,
            ),
        ];
        for (line, wanted) in expected {
            assert_eq!(line, wanted);
        }
    }

    #[test]
    fn the_wait_for_the_daemon_is_said_once_as_it_starts_and_once_as_it_ends() {
        let give_up_after = Duration::from_secs(90);
        let started = LINES.daemon_wait(
            &WaitEvent::Started(NotYetListening::SocketMissing),
            give_up_after,
        );
        assert_eq!(
            started,
            LINES.waiting_for_daemon(NotYetListening::SocketMissing.category(), give_up_after)
        );
        let parsed: Value = serde_json::from_str(&started).expect("a JSON line");
        assert_eq!(parsed["event"], "provider_waiting_for_daemon");
        assert_eq!(parsed["give_up_after_ms"], 90_000);
        let ended = WaitEnded {
            outcome: WaitOutcome::Connected,
            attempts: 4,
            waited: Duration::from_millis(1_500),
        };
        let ended_line = LINES.daemon_wait(&WaitEvent::Ended(ended), give_up_after);
        assert_eq!(ended_line, LINES.daemon_wait_ended(&ended));
        assert_eq!(
            ended_line,
            format!(
                r#"{{"attempts":4,"event":"provider_daemon_wait_ended","outcome":"{}","provider":"org.example.windows","waited_ms":1500}}"#,
                WaitOutcome::Connected.category()
            )
        );
    }

    #[test]
    fn counts_are_listed_in_one_order_and_a_category_appears_once_counted() {
        let mut counts = CategoryCounts::default();
        assert_eq!(
            LINES.counts(&counts),
            r#"{"counts":{},"event":"provider_counts","provider":"org.example.windows"}"#
        );
        counts.add_many(category::RESYNCS, 0);
        counts.bump(category::UPDATES_COALESCED);
        counts.add_each(["hidden", "hidden"]);
        counts.add_many(category::CHANGES_PUBLISHED, 3);
        assert_eq!(counts.count("hidden"), 2);
        assert_eq!(counts.count(category::RESYNCS), 0);
        assert_eq!(
            LINES.counts(&counts),
            r#"{"counts":{"changes_published":3,"hidden":2,"updates_coalesced":1},"event":"provider_counts","provider":"org.example.windows"}"#
        );
        counts.add_many("hidden", u64::MAX);
        assert_eq!(counts.count("hidden"), u64::MAX);
    }

    #[test]
    fn routine_counts_alone_change_nothing_apart_from_the_routine() {
        let mut earlier = CategoryCounts::default();
        earlier.bump(category::RESYNCS);
        let mut later = earlier.clone();
        later.bump(category::RESYNCS);
        later.add_many(category::CHANGES_PUBLISHED, 2);
        assert!(!later.changed_apart_from(&earlier, &category::ROUTINE));
        assert!(later.changed_in(&earlier, &[category::RESYNCS]));
        assert!(!later.changed_in(&earlier, &[category::FOCUS_TIMED_OUT]));
        later.bump(category::FOCUS_TIMED_OUT);
        assert!(later.changed_apart_from(&earlier, &category::ROUTINE));
        assert!(later.changed_in(&earlier, &[category::FOCUS_TIMED_OUT]));
        assert!(earlier.changed_apart_from(&later, &category::ROUTINE));
    }
}
