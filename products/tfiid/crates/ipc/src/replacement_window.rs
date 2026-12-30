//! How long a provider may go on replacing the Things its sessions hold.
//!
//! While a snapshot replaces what a session holds, both sets are held, up to
//! twice a bound. An honest provider is done in milliseconds. One that never
//! finishes, starts again, or breaks off would hold the double amount for as
//! long as it liked, so that time is limited, and the session ended past it.
//!
//! The time is one allowance for all the sessions of a provider id
//! ([`ReplacementAllowance`]), so coming back as a new session, or several
//! sessions taking turns, gains nothing. Time spent wears off at a tenth of the
//! time in which none of them replaces, so over any long while they replace for
//! about a tenth of it between them. Nobody is made to wait: a new session's
//! first snapshot replaces nothing, so it needs none of the allowance.

use std::future::{Future, pending, ready};
use std::pin::Pin;
use std::time::Duration;

use tokio::time::Instant;

use crate::clock::DaemonClock;

/// How many times longer than they replaced the sessions of an id must rest for
/// that time to have worn off.
const REST_PER_TIME_SPENT: u32 = 10;

/// What one provider id has spent of its window, over all its sessions.
#[derive(Debug, Default)]
pub(crate) struct ReplacementAllowance {
    /// Time spent replacing and not yet worn off, as of `counted_to`. Sessions
    /// that replace at once each spend it.
    spent: Duration,
    replacing_sessions: u32,
    counted_to: Option<Instant>,
}

impl ReplacementAllowance {
    fn count_to(&mut self, now: Instant) {
        let elapsed = self
            .counted_to
            .replace(now)
            .map_or(Duration::ZERO, |then| now.duration_since(then));
        self.spent = if self.replacing_sessions == 0 {
            self.spent.saturating_sub(elapsed / REST_PER_TIME_SPENT)
        } else {
            self.spent
                .saturating_add(elapsed.saturating_mul(self.replacing_sessions))
        };
    }

    /// A session began to replace its Things. Gives how long it has.
    fn begin(&mut self, now: Instant, window: Duration) -> Duration {
        self.count_to(now);
        self.replacing_sessions += 1;
        window.saturating_sub(self.spent)
    }

    /// A session that had begun is done, or has ended.
    fn finish(&mut self, now: Instant) {
        self.count_to(now);
        self.replacing_sessions = self.replacing_sessions.saturating_sub(1);
    }
}

/// One session's window, open while it replaces its Things.
#[derive(Default)]
pub(crate) struct ReplacementWindow {
    closes: Option<Pin<Box<dyn Future<Output = ()> + Send>>>,
}

impl ReplacementWindow {
    /// Follows whether the session is replacing its Things, after each of its
    /// messages and at its end. A replacement already followed gets no more
    /// time.
    pub(crate) fn follow(
        &mut self,
        is_replacing: bool,
        allowance: &mut ReplacementAllowance,
        window: Duration,
        clock: &dyn DaemonClock,
    ) {
        if is_replacing == self.closes.is_some() {
            return;
        }
        self.closes = if is_replacing {
            let left = allowance.begin(clock.now(), window);
            // A timer takes a moment even for no time at all, and more could
            // be reported in it.
            Some(if left.is_zero() {
                Box::pin(ready(()))
            } else {
                clock.sleep(left)
            })
        } else {
            allowance.finish(clock.now());
            None
        };
    }

    /// Completes when the window has closed on a replacement in progress, and
    /// never while there is none. Cancel safe.
    pub(crate) async fn closed(&mut self) {
        match self.closes.as_mut() {
            Some(closes) => closes.as_mut().await,
            None => pending().await,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::{ReplacementAllowance, ReplacementWindow};
    use crate::clock::ManualClock;

    const LENGTH: Duration = Duration::from_secs(2);

    /// Sessions of one provider id, on a clock moved by hand.
    #[derive(Default)]
    struct OneProvider {
        clock: ManualClock,
        allowance: ReplacementAllowance,
    }

    impl OneProvider {
        fn follow(&mut self, session: &mut ReplacementWindow, is_replacing: bool) {
            session.follow(is_replacing, &mut self.allowance, LENGTH, &self.clock);
        }

        /// A session replaces its Things for `spent`, and is done.
        fn replace_for(&mut self, spent: Duration) {
            let mut session = ReplacementWindow::default();
            self.follow(&mut session, true);
            self.clock.advance(spent);
            self.follow(&mut session, false);
        }

        /// How long another session's replacement would have now is `expected`.
        fn assert_next_has(&mut self, expected: Duration) {
            let mut session = ReplacementWindow::default();
            self.follow(&mut session, true);
            assert!(self.clock.is_sleeping(expected));
        }
    }

    #[test]
    fn following_a_replacement_again_does_not_give_it_more_time() {
        let mut provider = OneProvider::default();
        let mut session = ReplacementWindow::default();
        provider.follow(&mut session, true);
        provider.clock.advance(Duration::from_millis(1_999));
        provider.follow(&mut session, true);
        assert!(provider.clock.is_sleeping(LENGTH));
        provider.clock.advance(Duration::from_millis(1));
        assert!(!provider.clock.is_sleeping(LENGTH));
    }

    #[test]
    fn a_replacement_straight_after_another_has_only_what_was_left() {
        let mut provider = OneProvider::default();
        provider.replace_for(Duration::from_millis(1_900));
        provider.assert_next_has(Duration::from_millis(100));
    }

    #[test]
    fn time_spent_wears_off_at_a_tenth_of_the_rest() {
        let mut provider = OneProvider::default();
        provider.replace_for(Duration::from_secs(1));
        provider.clock.advance(Duration::from_secs(4));
        provider.assert_next_has(Duration::from_millis(1_400));
    }

    #[test]
    fn a_long_rest_gives_the_whole_window_back_and_no_more() {
        let mut provider = OneProvider::default();
        provider.replace_for(Duration::from_secs(1));
        provider.clock.advance(Duration::from_secs(3_600));
        provider.assert_next_has(LENGTH);
    }

    #[test]
    fn sessions_that_replace_at_once_each_spend_the_allowance() {
        let mut provider = OneProvider::default();
        let mut first = ReplacementWindow::default();
        let mut second = ReplacementWindow::default();
        provider.follow(&mut first, true);
        provider.follow(&mut second, true);
        provider.clock.advance(Duration::from_millis(500));
        provider.follow(&mut first, false);
        provider.clock.advance(Duration::from_millis(500));
        provider.follow(&mut second, false);
        provider.assert_next_has(Duration::from_millis(500));
    }
}
