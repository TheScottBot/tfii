//! The window provider's behaviour, through its public interface and the
//! window system double only (WE7). One test crate with shared fixtures and
//! one double, so neither is written twice (datum 0.7).

mod bounds;
mod change_publishing;
mod coalescing;
mod contract_suite;
mod degraded_status;
mod enumeration;
mod filtering;
mod fixtures;
mod focus;
mod session;
mod window_system_double;
