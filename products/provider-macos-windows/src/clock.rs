//! The time, as the provider's logic and its session read it. The two run on
//! different threads and share each focus's deadline, so they share a clock
//! too. The executable runs on the system's; a test moves its own by hand,
//! so no test waits for time to pass or depends on how fast it does (T47).

use std::future::Future;
use std::pin::Pin;
use std::time::Instant;

/// A clock both threads read.
pub trait Clock: Send + Sync {
    fn now(&self) -> Instant;

    /// Completes once the clock reads `deadline` or later.
    fn sleep_until(&self, deadline: Instant) -> Pin<Box<dyn Future<Output = ()> + Send + '_>>;
}

/// The system's monotonic clock.
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> Instant {
        Instant::now()
    }

    fn sleep_until(&self, deadline: Instant) -> Pin<Box<dyn Future<Output = ()> + Send + '_>> {
        Box::pin(tokio::time::sleep_until(tokio::time::Instant::from_std(
            deadline,
        )))
    }
}

#[cfg(test)]
mod tests {
    use std::future::poll_fn;
    use std::task::Poll;
    use std::time::Duration;

    use tfii_provider_contract::waits::HeldTime;

    use super::*;

    #[tokio::test(start_paused = true)]
    async fn the_system_clocks_sleep_ends_at_its_deadline_and_no_earlier() {
        let time = HeldTime::hold();
        let deadline = tokio::time::Instant::now().into_std() + Duration::from_secs(2);
        let mut sleep = SystemClock.sleep_until(deadline);
        let mut has_ended =
            async || poll_fn(|context| Poll::Ready(sleep.as_mut().poll(context).is_ready())).await;
        assert!(!has_ended().await, "ended with no time passed");
        time.advance(Duration::from_millis(1_999)).await;
        assert!(!has_ended().await, "ended a millisecond early");
        time.advance(Duration::from_millis(1)).await;
        assert!(has_ended().await, "still asleep at its deadline");
    }

    #[test]
    fn the_system_clock_reads_the_system_s_time() {
        let before = Instant::now();
        let read = SystemClock.now();
        assert!(before <= read && read <= Instant::now());
    }
}
