//! The Windows window provider's behaviour, through its public interface and
//! the Win32 double only (WE11). One test crate with shared fixtures and one
//! double, so neither is written twice (datum 0.7).

mod coalescing;
// The contract suite and the session tests run against the provider
// contract's daemon double, which listens on a Unix domain socket and is
// built on Unix alone until the Windows transport of WD15 exists.
#[cfg(unix)]
mod contract_suite;
mod double;
mod enumeration;
mod fixtures;
mod focus;
mod observability;
mod publishing_rule;
#[cfg(unix)]
mod session;
mod status;
mod title_reading;
