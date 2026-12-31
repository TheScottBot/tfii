//! The window provider's behaviour, through its public interface and the
//! window system double only (WE7). One test crate with shared fixtures and
//! one double, so neither is written twice (datum 0.7).

// Asking is timed by the session, so it is tested through one.
#[cfg(unix)]
mod asking;
mod bounds;
mod change_publishing;
mod chosen_applications;
mod coalescing;
// The contract suite and the session tests run against the provider
// contract's daemon double, which listens on a Unix domain socket and is built
// on Unix alone until the Windows transport of WD15 exists.
#[cfg(unix)]
mod contract_suite;
#[cfg(unix)]
mod daemon_wait;
mod degraded_status;
mod enumeration;
mod filtering;
mod fixtures;
mod focus;
mod independent_chosen_applications;
#[cfg(unix)]
mod session;
mod window_system_double;
