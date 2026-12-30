//! How long a provider session may go on replacing the Things it holds.
//!
//! While a snapshot replaces what a session holds, both sets are held, up to
//! twice a bound. An honest provider is done in milliseconds. One that never
//! finishes, starts again, or breaks off would hold the double amount for as
//! long as it liked, so that time is limited, and the session ended past it.
//!
//! The time spent is kept from one replacement to the next, and wears off at a
//! tenth of the time spent not replacing. So a session that finishes just in
//! time and starts again at once has only what was left, and over any long
//! while replaces for at most about a tenth of it.

use std::future::{Future, pending};
use std::pin::Pin;
use std::time::Duration;

use tokio::time::Instant;

use crate::clock::DaemonClock;

/// How many times longer than it replaced a session must rest for that time to
/// have worn off.
const REST_PER_TIME_SPENT: u32 = 10;

/// A replacement in progress.
struct Replacing {
    since: Instant,
    closes: Pin<Box<dyn Future<Output = ()> + Send>>,
}

/// One session's window.
pub(crate) struct ReplacementWindow {
    length: Duration,
    /// Time spent replacing and not yet worn off, as of `rested_since`.
    spent: Duration,
    rested_since: Option<Instant>,
    replacing: Option<Replacing>,
}

impl ReplacementWindow {
    pub(crate) const fn new(length: Duration) -> Self {
        Self {
            length,
            spent: Duration::ZERO,
            rested_since: None,
            replacing: None,
        }
    }

    /// Follows whether the session is replacing its Things, after each of its
    /// messages. A replacement already followed keeps its first moment.
    pub(crate) fn follow(&mut self, is_replacing: bool, clock: &dyn DaemonClock) {
        if is_replacing == self.replacing.is_some() {
            return;
        }
        let now = clock.now();
        if let Some(finished) = self.replacing.take() {
            self.spent += now.duration_since(finished.since);
            self.rested_since = Some(now);
            return;
        }
        if let Some(rested_since) = self.rested_since {
            let worn_off = now.duration_since(rested_since) / REST_PER_TIME_SPENT;
            self.spent = self.spent.saturating_sub(worn_off);
        }
        self.replacing = Some(Replacing {
            since: now,
            closes: clock.sleep(self.length.saturating_sub(self.spent)),
        });
    }

    /// Completes when the window has closed on a replacement in progress, and
    /// never while there is none. Cancel safe.
    pub(crate) async fn closed(&mut self) {
        match self.replacing.as_mut() {
            Some(replacing) => replacing.closes.as_mut().await,
            None => pending().await,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::ReplacementWindow;
    use crate::clock::ManualClock;

    const LENGTH: Duration = Duration::from_secs(2);

    /// A window whose session replaced its Things for `spent`, then rested.
    fn window_after(spent: Duration, rest: Duration) -> (ReplacementWindow, ManualClock) {
        let clock = ManualClock::new();
        let mut window = ReplacementWindow::new(LENGTH);
        window.follow(true, &clock);
        clock.advance(spent);
        window.follow(false, &clock);
        clock.advance(rest);
        window.follow(true, &clock);
        (window, clock)
    }

    #[test]
    fn following_a_replacement_again_does_not_give_it_more_time() {
        let clock = ManualClock::new();
        let mut window = ReplacementWindow::new(LENGTH);
        window.follow(true, &clock);
        clock.advance(Duration::from_millis(1_999));
        window.follow(true, &clock);
        assert!(clock.is_sleeping(LENGTH));
        clock.advance(Duration::from_millis(1));
        assert!(!clock.is_sleeping(LENGTH));
    }

    #[test]
    fn a_replacement_straight_after_another_has_only_what_was_left() {
        let (_window, clock) = window_after(Duration::from_millis(1_900), Duration::ZERO);
        assert!(clock.is_sleeping(Duration::from_millis(100)));
    }

    #[test]
    fn time_spent_wears_off_at_a_tenth_of_the_rest() {
        let (_window, clock) = window_after(Duration::from_secs(1), Duration::from_secs(4));
        assert!(clock.is_sleeping(Duration::from_millis(1_400)));
    }

    #[test]
    fn a_long_rest_gives_the_whole_window_back_and_no_more() {
        let (_window, clock) = window_after(Duration::from_secs(1), Duration::from_secs(3_600));
        assert!(clock.is_sleeping(LENGTH));
    }
}
