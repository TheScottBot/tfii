//! The tfii window provider for macOS (section 9, WE7).
//!
//! It lists regular applications through the workspace, reads each one's
//! windows through the Accessibility API (never the window list's names,
//! which need Screen Recording: WF1, WR15), publishes the titled ones that
//! are standard windows or minimised as Things of kind `macos.window`,
//! follows changes through accessibility observers and application launch
//! and termination with a periodic resync behind them, coalesces rapid
//! retitles, and focuses a window by unminimising and raising it, then
//! activating its application.
//!
//! The logic is portable and free of `unsafe`; it reaches the platform only
//! through [`window_system::WindowSystem`]. The one implementation of that
//! trait, `accessibility`, is built on macOS alone and holds every `unsafe`
//! block in this product, each with the reason it is sound (section 3).

#[cfg(target_os = "macos")]
#[allow(unsafe_code)]
pub mod accessibility;
pub mod change_coalescer;
pub mod observability;
pub mod provider_session;
pub mod provider_values;
pub mod publishing_rule;
pub mod read_queue;
pub mod window_provider;
pub mod window_system;
pub mod window_tracker;
