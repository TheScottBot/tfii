//! The Rust client library for the tfii protocol (section 3): connect, hello,
//! call and subscribe, for consumers and providers alike. It depends only on
//! shared crates and the async runtime, so every product can use it without
//! depending on another product (datum Module B).
//!
//! The transport sits behind [`transport::connect`], so everything above it is
//! the same on every platform (section 11): a Unix domain socket on macOS,
//! and on Windows the named pipe of WD15, whose rules are in [`named_pipe`].
//!
//! `unsafe` is forbidden except, on Windows, in the Win32 layer under
//! `src/win32`, which reads tokens, sessions and pipe process ids
//! (section 3's allowlist).
#![cfg_attr(not(windows), forbid(unsafe_code))]

pub mod bounds;
pub mod connection;
pub mod consumer;
pub mod contract_values;
pub mod daemon_wait;
#[cfg(target_os = "macos")]
pub mod directory_watch;
pub mod endpoint;
pub mod envelope;
pub mod framing;
pub mod named_pipe;
pub mod provider;
pub mod transport;
#[cfg(windows)]
pub mod win32;
pub mod wire_budget;

pub use connection::{CallError, ConnectionCounters};
pub use consumer::{ClientError, ConsumerClient, SubscriptionError, Welcome};
pub use daemon_wait::{DaemonWait, FailedWait, NotYetListening, WaitOutcome};
pub use endpoint::DaemonEndpoint;
pub use provider::{FocusRequest, ProviderClient, ProviderHello, SendError};
