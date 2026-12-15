//! The tfii window provider for Windows (section 9's Windows part of
//! specification revision 27, WE11).
//!
//! It lists top level windows with `EnumWindows`, publishes those a user
//! would switch to, by a rule close to Alt+Tab's, as Things of kind
//! `win32.window`, follows changes through an out of context
//! `SetWinEventHook` with a periodic resync behind it, coalesces rapid
//! changes per window, and focuses a window by restoring it if minimised,
//! asking for the foreground, and confirming that it took. It uses
//! documented Win32 and COM interfaces only, and no UI Automation.
//!
//! The logic is portable and free of `unsafe`; it reaches the platform only
//! through [`window_system::WindowSystem`], so it is built and tested on any
//! platform against a double. The one implementation of that trait, `win32`,
//! is built on Windows alone and holds every `unsafe` block in this product,
//! each with the reason it is sound (section 3).

pub mod observability;
pub mod provider_session;
pub mod provider_values;
pub mod publishing_rule;
pub mod title_reading;
#[cfg(windows)]
#[allow(unsafe_code)]
pub mod win32;
pub mod window_provider;
pub mod window_system;
pub mod window_tracker;
