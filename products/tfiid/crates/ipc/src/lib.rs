//! The tfii daemon's transport, peer checks and sessions (section 11, WE5).
//!
//! The transport sits behind [`transport::ConnectionListener`]: macOS listens
//! on a Unix domain socket in a per user directory, and Windows on the per
//! user, per session named pipe of WD15. Every accepted connection's user is
//! checked against the daemon's own ([`peer`]), then says hello with its
//! version and role, and a provider is checked to be the program it should be
//! ([`provider_program`]). Consumers list, search, get, focus, list providers and
//! subscribe; providers run the lifecycle of section 5 through the registry.
//! Subscriptions never replay: a subscriber that returns or falls behind gets
//! a fresh snapshot. A subscription may carry a filter query, parsed once by
//! the daemon, and then holds only the Things it matches. A new session of an
//! owned provider after an unexpected end is counted as a restart, and the
//! daemon starts nothing itself (WD2).
//!
//! No `unsafe` is needed on macOS: the peer's credentials come from the
//! runtime's safe `peer_cred` (Plan record, section 7), its audit token from
//! `nix`, and what macOS says of it from `tfii-program-identity`. On Windows the pipe's
//! security descriptor and its client's process id need Win32 calls, which
//! sit in `src/win32` alone (section 3's allowlist).
#![cfg_attr(not(windows), forbid(unsafe_code))]

pub mod clock;
pub mod configuration;
mod connection;
mod consumer_session;
pub mod daemon;
pub mod events;
mod filtered_feed;
pub mod peer;
pub mod provider_program;
mod provider_session;
mod replacement_window;
mod state;
pub mod subscription;
mod thing_accounting;
pub mod transport;
#[cfg(windows)]
mod win32;

pub use daemon::{Daemon, DaemonSettings};
