//! Time for the daemon's waits, behind one interface so tests control it. The
//! focus, hello and write timeouts, and the replacement window, all wait on a
//! [`DaemonClock`]: the running daemon uses the runtime's timer, and tests a
//! [`ManualClock`] that moves only when told, so a timeout is tested at its
//! exact value and never by waiting for it.

use std::future::Future;
use std::pin::Pin;
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use tokio::sync::{Notify, oneshot};
use tokio::time::Instant;

/// A source of sleeps, and of the moment they are measured from.
pub trait DaemonClock: Send + Sync + 'static {
    /// The moment this clock stands at.
    fn now(&self) -> Instant;

    /// A future that completes once `duration` has passed on this clock.
    fn sleep(&self, duration: Duration) -> Pin<Box<dyn Future<Output = ()> + Send>>;
}

/// The runtime's own timer, for the running daemon.
#[derive(Debug, Default, Clone, Copy)]
pub struct RuntimeClock;

impl DaemonClock for RuntimeClock {
    fn now(&self) -> Instant {
        Instant::now()
    }

    fn sleep(&self, duration: Duration) -> Pin<Box<dyn Future<Output = ()> + Send>> {
        Box::pin(tokio::time::sleep(duration))
    }
}

/// How long [`ManualClock::wait_for_sleeper`] waits, in real time, for a
/// sleep that never starts. The sleep's start is what ends the wait; this
/// only ends a broken test, so it is far more than a loaded machine needs.
pub const SLEEPER_BACKSTOP: Duration = Duration::from_secs(30);

struct Sleeper {
    wakes_at: Duration,
    requested: Duration,
    wake: oneshot::Sender<()>,
}

/// A clock that moves only when a test advances it.
pub struct ManualClock {
    started_at: Instant,
    state: Mutex<ManualState>,
    sleeper_added: Notify,
}

#[derive(Default)]
struct ManualState {
    now: Duration,
    sleepers: Vec<Sleeper>,
}

impl Default for ManualClock {
    fn default() -> Self {
        Self {
            started_at: Instant::now(),
            state: Mutex::default(),
            sleeper_added: Notify::default(),
        }
    }
}

impl ManualClock {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Moves the clock on, waking every sleep that has come due.
    pub fn advance(&self, by: Duration) {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        state.now += by;
        let now = state.now;
        let sleepers = std::mem::take(&mut state.sleepers);
        for sleeper in sleepers {
            if sleeper.wakes_at <= now {
                // A sleep dropped before it was due has nobody to wake.
                let _ = sleeper.wake.send(());
            } else if !sleeper.wake.is_closed() {
                state.sleepers.push(sleeper);
            }
        }
    }

    /// Waits, at most the [`SLEEPER_BACKSTOP`], until something is sleeping
    /// for exactly `requested`. Returns whether it appeared.
    pub async fn wait_for_sleeper(&self, requested: Duration) -> bool {
        let deadline = Instant::now() + SLEEPER_BACKSTOP;
        loop {
            let added = self.sleeper_added.notified();
            if self.is_sleeping(requested) {
                return true;
            }
            if tokio::time::timeout_at(deadline, added).await.is_err() {
                return self.is_sleeping(requested);
            }
        }
    }

    /// Whether something is still in a sleep of exactly `requested`. A sleep
    /// that has come due is over as soon as the clock is moved, so this tells
    /// at once what no wait could: that a moment has not yet woken it.
    #[must_use]
    pub fn is_sleeping(&self, requested: Duration) -> bool {
        self.state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .sleepers
            .iter()
            .any(|sleeper| sleeper.requested == requested && !sleeper.wake.is_closed())
    }
}

impl DaemonClock for ManualClock {
    fn now(&self) -> Instant {
        self.started_at
            + self
                .state
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .now
    }

    fn sleep(&self, duration: Duration) -> Pin<Box<dyn Future<Output = ()> + Send>> {
        let (wake, woken) = oneshot::channel();
        {
            let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
            // Sleeps already dropped are pruned here, so the list holds only
            // live waits, each bounded by the daemon's own bounds.
            state.sleepers.retain(|sleeper| !sleeper.wake.is_closed());
            let wakes_at = state.now + duration;
            state.sleepers.push(Sleeper {
                wakes_at,
                requested: duration,
                wake,
            });
        }
        self.sleeper_added.notify_waiters();
        Box::pin(async move {
            // A clock dropped mid sleep ends the sleep too.
            let _ = woken.await;
        })
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::{DaemonClock, ManualClock};

    #[tokio::test]
    async fn a_manual_sleep_ends_exactly_when_the_clock_reaches_it() {
        let clock = ManualClock::new();
        let sleeping = tokio::spawn(clock.sleep(Duration::from_secs(2)));
        assert!(clock.wait_for_sleeper(Duration::from_secs(2)).await);
        clock.advance(Duration::from_millis(1999));
        assert!(clock.is_sleeping(Duration::from_secs(2)));
        clock.advance(Duration::from_millis(1));
        assert!(!clock.is_sleeping(Duration::from_secs(2)));
        sleeping.await.expect("woken");
    }

    #[tokio::test(start_paused = true)]
    async fn waiting_for_a_sleeper_that_never_comes_gives_up() {
        let clock = ManualClock::new();
        assert!(!clock.wait_for_sleeper(Duration::from_secs(1)).await);
    }
}
