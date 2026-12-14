//! The Rust client library for the tfii protocol (section 3): connect, hello,
//! call and subscribe, for consumers and providers alike. It depends only on
//! shared crates and the async runtime, so every product can use it without
//! depending on another product (datum Module B).
//!
//! The transport sits behind [`transport::connect`], so everything above it is
//! the same on every platform (section 11). On Windows it fails loudly until
//! the named pipe of WD15 is built.
#![forbid(unsafe_code)]

pub mod bounds;
pub mod connection;
pub mod consumer;
pub mod contract_values;
pub mod daemon_wait;
pub mod endpoint;
pub mod envelope;
pub mod framing;
pub mod provider;
pub mod transport;
pub mod wire_budget;

pub use connection::{CallError, ConnectionCounters};
pub use consumer::{ClientError, ConsumerClient, SubscriptionError, Welcome};
pub use daemon_wait::{DaemonWait, NotYetListening, WaitEnded, WaitEvent, WaitOutcome};
pub use endpoint::DaemonEndpoint;
pub use provider::{FocusRequest, ProviderClient, ProviderHello, SendError};
