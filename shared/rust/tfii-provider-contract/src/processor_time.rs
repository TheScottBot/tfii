//! What a piece of work costs, for the tests of a cost (T47).

use std::time::Duration;

/// What `work` gives, and this thread's processor time in it, so a machine
/// busy with other work adds none of the time spent waiting behind it. There
/// is no time off macOS, where nothing safe reads that: the clock on the wall
/// would measure the machine's other work too.
///
/// # Panics
///
/// Never in practice: every macOS thread has a processor time.
pub fn with_its_processor_time<Outcome>(
    work: impl FnOnce() -> Outcome,
) -> (Outcome, Option<Duration>) {
    #[cfg(target_os = "macos")]
    {
        let now = || {
            Duration::from(
                nix::time::clock_gettime(nix::time::ClockId::CLOCK_THREAD_CPUTIME_ID)
                    .expect("every thread has a processor time"),
            )
        };
        let before = now();
        let outcome = work();
        (outcome, Some(now().saturating_sub(before)))
    }
    #[cfg(not(target_os = "macos"))]
    (work(), None)
}
