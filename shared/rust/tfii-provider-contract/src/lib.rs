//! The provider contract suite (section 5) and both doubles.
//!
//! One suite in `shared` defines correct provider behaviour from the daemon's
//! side. Every provider runs it against the [`daemon_double`], and the daemon
//! runs its own tests against the [`provider_double`], which itself passes the
//! suite (datum 0.17 item 18: contract tests against a double on each side,
//! not an end to end suite).
//!
//! It lives under `shared/rust/` because every provider product and the
//! daemon need it, and products may depend only on `shared` (datum Module B);
//! the window providers are required to depend on it (section 3). It is a
//! test harness: products take it as a development dependency only, so no
//! shipped artefact contains it.
//!
//! The daemon double and the suite listen on a Unix domain socket, so they
//! build on Unix only until the Windows transport of WD15 exists.
#![forbid(unsafe_code)]

#[cfg(unix)]
pub mod daemon_double;
pub mod fixtures;
pub mod processor_time;
pub mod provider_double;
pub mod raw_peer;
pub mod spawned_child;
#[cfg(unix)]
pub mod suite;
pub mod waits;
