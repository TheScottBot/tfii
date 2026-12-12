//! Independent tests of the registry, written against the specification and
//! the public interface only, apart from the development suite in
//! `tests/registry`.
//!
//! The development suite's fixtures are shared by path rather than copied, so
//! no fixture is written twice (datum 0.7). Not every fixture is used here, so
//! the unused ones are allowed.

#[allow(dead_code, reason = "shared fixtures, not all of them used here")]
#[path = "../registry/fixtures.rs"]
mod fixtures;

mod alias_probes;
mod associator_probes;
mod bounds_probes;
mod eviction_probes;
mod feed_probes;
mod identity_probes;
mod parent_probes;
mod probe_fixtures;
mod random_runs;
mod snapshot_probes;
mod subscriber;
