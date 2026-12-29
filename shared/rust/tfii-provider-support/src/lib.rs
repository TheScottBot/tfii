//! What every window provider shares (datum 0.7, T22): the structured lines
//! it writes and the counts it keeps ([`observability`]), the rule that
//! coalesces rapid window changes before they are published
//! ([`change_coalescer`]), the title a window is published under
//! ([`window_title`]), and why a session ended ([`session_end`]).
//!
//! Portable and free of platform code, so it is built and tested on every
//! platform. The session loops stay in each provider: the macOS provider's
//! logic runs on an engine thread of its own, the Windows provider's in one
//! loop.

pub mod change_coalescer;
pub mod observability;
pub mod session_end;
pub mod window_title;
