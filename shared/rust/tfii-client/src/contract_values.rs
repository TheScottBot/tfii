//! Values both sides of the provider contract rely on, held once so the
//! daemon that enforces them and every provider tested against them read the
//! same number (datum 0.7). Each is open for the author (Appendix A), and
//! could move into the schema's own values when the protocol is frozen.

use std::time::Duration;

/// How long the daemon waits for a provider's focus result before it answers
/// the consumer `failed` with `timed_out` (section 8).
///
/// Two seconds. Experiment 2 raised windows on other Spaces and from the Dock
/// on every attempt, and the slowest step it exercises is the Space switch
/// animation, well under a second. A browser tab focused through the native
/// host and the extension adds two local message hops. Past two seconds a
/// user who pressed Return has already concluded nothing happened, so a
/// longer wait only delays the failure they need to see (WR11).
pub const FOCUS_TIMEOUT: Duration = Duration::from_secs(2);

/// How long either side waits for one line to be written before it ends the
/// connection: a peer that stops reading must never hold the writer for
/// ever (datum 0.10).
///
/// Five seconds, the daemon's own write timeout. A local peer reads a line
/// of the largest message, 4 MiB, in milliseconds, so a write still blocked
/// after five seconds is a hung or hostile peer, never a slow one.
pub const WRITE_TIMEOUT: Duration = Duration::from_secs(5);

#[cfg(test)]
mod tests {
    use super::*;

    /// The other tests measure against the constant, so its size is held
    /// here alone.
    #[test]
    fn a_line_is_given_five_seconds_to_be_written() {
        assert_eq!(WRITE_TIMEOUT, Duration::from_secs(5));
    }
}
