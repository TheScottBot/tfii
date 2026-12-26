//! What a piece of work costs, for the tests of a cost (T47).

use std::time::Duration;

/// What `work` gives, and this thread's processor time in it, so a machine
/// busy with other work adds none of the time spent waiting behind it. Off
/// macOS, where nothing safe reads that, the clock on the wall stands in.
///
/// # Panics
///
/// Never in practice: every macOS thread has a processor time.
pub fn with_its_processor_time<Outcome>(work: impl FnOnce() -> Outcome) -> (Outcome, Duration) {
    #[cfg(target_os = "macos")]
    let now = || {
        Duration::from(
            nix::time::clock_gettime(nix::time::ClockId::CLOCK_THREAD_CPUTIME_ID)
                .expect("every thread has a processor time"),
        )
    };
    #[cfg(not(target_os = "macos"))]
    let now = {
        let started = std::time::Instant::now();
        move || started.elapsed()
    };
    let before = now();
    let outcome = work();
    (outcome, now().saturating_sub(before))
}
