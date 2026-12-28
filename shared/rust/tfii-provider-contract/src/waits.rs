//! How a test waits: for the thing itself, never for a time (T47). What is
//! waited for is an event, such as a line written, a double told or a
//! process ended. A time stands behind it only as the [`BACKSTOP`], so that
//! a broken test ends and says what never came. Where time is what a test is
//! about, it moves a clock by hand: [`HeldTime`] for code on tokio's clock.

use std::future::Future;
use std::io::Write;
use std::pin::pin;
use std::sync::mpsc;
use std::time::Duration;

use tokio::sync::oneshot;

#[cfg(unix)]
use crate::spawned_child::{kill_this_program, stop_every_child};

/// How long a test waits for something that should come at once, before it
/// is judged broken. Far beyond what a loaded machine needs, so that it
/// never decides whether a sound test passes.
pub const BACKSTOP: Duration = Duration::from_secs(30);

/// Waits for `event`, which the test needs to go on.
///
/// The backstop is real time whatever has become of tokio's clock, so it
/// holds under [`HeldTime`] and under a paused clock too.
///
/// # Panics
///
/// When the event does not come within the [`BACKSTOP`], naming `awaited`. A
/// test whose thread is never given back, because the code under test blocks
/// it or spins on it, cannot be told so; after a second [`BACKSTOP`] the
/// whole program is ended instead, naming `awaited` too. Nothing is dropped
/// then, so the program's own children are stopped first; on Windows they
/// are not, and one that another test holds may outlive the program.
pub async fn within_backstop<Outcome>(
    awaited: &str,
    event: impl Future<Output = Outcome>,
) -> Outcome {
    within_real_time(BACKSTOP, BACKSTOP, awaited, event).await
}

async fn within_real_time<Outcome>(
    backstop: Duration,
    time_to_say_so: Duration,
    awaited: &str,
    event: impl Future<Output = Outcome>,
) -> Outcome {
    // Dropped when the event comes, which ends the thread at once.
    let (_event_came, still_waiting) = mpsc::channel::<()>();
    let (give_up, backstop_reached) = oneshot::channel();
    let held_up = format!("a test's thread was never given back, waiting for {awaited}\n");
    std::thread::spawn(move || {
        let timed_out = Err(mpsc::RecvTimeoutError::Timeout);
        if still_waiting.recv_timeout(backstop) != timed_out {
            return;
        }
        let _ = give_up.send(());
        if still_waiting.recv_timeout(time_to_say_so) == timed_out {
            // Written past the test harness's capture, which is lost here.
            let _ = std::io::stderr().write_all(held_up.as_bytes());
            #[cfg(unix)]
            {
                stop_every_child();
                kill_this_program();
            }
            std::process::abort();
        }
    });
    let mut event = pin!(event);
    tokio::select! {
        biased;
        outcome = &mut event => outcome,
        Ok(()) = backstop_reached => panic!("still waiting after {backstop:?} for {awaited}"),
    }
}

/// Takes the next thing sent to a thread that is not on a runtime.
///
/// # Panics
///
/// When nothing comes within the [`BACKSTOP`] or the sender has gone,
/// naming `awaited`.
#[must_use]
pub fn receive_within_backstop<Item>(awaited: &str, receiver: &mpsc::Receiver<Item>) -> Item {
    receiver
        .recv_timeout(BACKSTOP)
        .unwrap_or_else(|why| panic!("waiting for {awaited}: {why}"))
}

/// Tokio's clock, standing still until it is moved by hand.
///
/// Tokio's own paused clock runs on by itself whenever the runtime is idle,
/// which it is while a socket or another thread is about to answer. This one
/// does not: tokio leaves a paused clock alone while a blocking task runs
/// ("Preventing auto-advance", `tokio::time::pause`), and one runs for as
/// long as this is held.
pub struct HeldTime {
    _released_when_dropped: mpsc::Sender<()>,
}

impl HeldTime {
    /// Holds the clock of a test that starts with it paused
    /// (`#[tokio::test(start_paused = true)]`). Paused from the start it
    /// stands on a whole millisecond, the finest tokio's timers tell apart,
    /// so a wait ends exactly when it is due.
    ///
    /// # Panics
    ///
    /// When the clock runs.
    #[must_use]
    pub fn hold() -> Self {
        assert!(
            !runs(),
            "the test must start with its clock paused: #[tokio::test(start_paused = true)]"
        );
        let (released_when_dropped, released) = mpsc::channel::<()>();
        tokio::task::spawn_blocking(move || {
            let _ = released.recv();
        });
        Self {
            _released_when_dropped: released_when_dropped,
        }
    }

    /// Moves the clock on, ending every wait that is then due.
    pub async fn advance(&self, duration: Duration) {
        tokio::time::advance(duration).await;
    }
}

/// Whether tokio's clock moves while real time does.
fn runs() -> bool {
    // Tokio's is read first and last, so real time moves on between its two
    // readings. Read second, it could already stand at the tick the loop
    // ends on, and a running clock would look held.
    let held = tokio::time::Instant::now();
    let real = std::time::Instant::now();
    while real.elapsed().is_zero() {
        std::hint::spin_loop();
    }
    tokio::time::Instant::now() != held
}

#[cfg(test)]
mod tests {
    use tokio::time::Instant;

    use super::*;
    use crate::spawned_child::output_within_backstop;

    /// `SIGKILL`, the same on every system with signals.
    #[cfg(unix)]
    const KILL_SIGNAL: i32 = 9;

    #[tokio::test]
    async fn an_event_that_comes_gives_its_outcome() {
        assert_eq!(within_backstop("a value", async { 7 }).await, 7);
    }

    #[tokio::test(start_paused = true)]
    #[should_panic(expected = "for a line that never comes")]
    async fn an_event_that_never_comes_is_named_even_when_the_clock_stands_still() {
        let _time = HeldTime::hold();
        within_real_time(
            Duration::ZERO,
            BACKSTOP,
            "a line that never comes",
            std::future::pending::<()>(),
        )
        .await;
    }

    fn this_program(arguments: &[&str]) -> std::process::Output {
        output_within_backstop(
            "this program, started again, to end",
            std::process::Command::new(std::env::current_exe().expect("this program"))
                .args(arguments),
        )
    }

    /// Run by the test below, in a program of its own, which it ends. The
    /// child writes where the program does, so the program's output ends only
    /// once the child has been stopped too.
    #[tokio::test]
    #[ignore = "never ends by itself"]
    async fn a_thread_never_given_back() {
        #[cfg(unix)]
        let _child = crate::spawned_child::SpawnedChild::spawn(
            std::process::Command::new("/bin/sleep").arg("3600"),
        );
        within_real_time(Duration::ZERO, Duration::ZERO, "a turn", async {
            loop {
                std::thread::park();
            }
        })
        .await;
    }

    #[test]
    fn a_test_whose_thread_is_never_given_back_is_ended_and_named() {
        let ended = this_program(&[
            "--ignored",
            "--exact",
            "waits::tests::a_thread_never_given_back",
        ]);
        assert!(!ended.status.success());
        #[cfg(unix)]
        assert_eq!(
            std::os::unix::process::ExitStatusExt::signal(&ended.status),
            Some(KILL_SIGNAL),
            "anything else is a crash, which macOS files a report of"
        );
        let said = String::from_utf8_lossy(&ended.stderr);
        assert!(
            said.contains("never given back, waiting for a turn"),
            "{said}"
        );
    }

    #[test]
    #[should_panic(expected = "waiting for a message")]
    fn a_sender_that_has_gone_is_told_at_once() {
        let (sender, receiver) = mpsc::channel::<()>();
        drop(sender);
        let () = receive_within_backstop("a message", &receiver);
    }

    #[tokio::test]
    #[should_panic(expected = "start_paused = true")]
    async fn a_clock_that_runs_cannot_be_held() {
        let _time = HeldTime::hold();
    }

    /// The clock must not run on while the runtime waits for another thread,
    /// as tokio's paused clock alone would.
    #[tokio::test(start_paused = true)]
    async fn held_time_stands_still_while_another_thread_works_and_moves_when_told() {
        let time = HeldTime::hold();
        let started = Instant::now();
        let mut due = pin!(tokio::time::sleep(Duration::from_secs(3)));
        let (ask, asked) = mpsc::channel();
        let (reply, answer) = oneshot::channel();
        let answering = std::thread::spawn(move || {
            let asked = asked.recv();
            // Work long enough for the runtime to have gone idle, where
            // tokio's paused clock runs on.
            let listed = this_program(&["--list"]);
            assert!(listed.status.success());
            let _ = reply.send(asked);
        });
        let answer = async {
            tokio::task::yield_now().await;
            ask.send(7).expect("the thread listens");
            answer.await.expect("the thread answers")
        };
        tokio::select! {
            biased;
            () = &mut due => panic!("the clock ran on by itself"),
            answer = answer => assert_eq!(answer, Ok(7)),
        }
        assert_eq!(started.elapsed(), Duration::ZERO);
        time.advance(Duration::from_secs(3)).await;
        within_backstop("the sleep now due", due).await;
        assert_eq!(started.elapsed(), Duration::from_secs(3));
        answering.join().expect("answered");
    }
}
