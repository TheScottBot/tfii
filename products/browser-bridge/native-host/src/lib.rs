//! The tfii browser bridge's native messaging host (section 10, WE8).
//!
//! A browser starts the host when the extension connects to it, one host per
//! connection, and talks to it over standard input and output in native
//! messages: a 32 bit length in native byte order, then UTF-8 JSON. The
//! extension speaks the tfii provider protocol itself, with types generated
//! from `shared/protocol`; the host relays it to the daemon's socket as
//! lines, and the daemon's answers back as native messages.
//!
//! The host is the trust boundary between the browser and the daemon
//! (section 22). It refuses to start for any caller but this extension, lets
//! through only the messages a provider sends and receives, decodes each with
//! the bounded codec before relaying it, and adds the one fact the extension
//! cannot know: the browser's process id, as an anchor on each browser
//! window, so the associator can link tabs to the window provider's windows.
//! It also reads the configuration file (section 15) at its start and on
//! each change, and gives the extension the bridge's settings from it.
//!
//! The browser owns the host's lifecycle (section 15): tfii never starts,
//! keeps or restarts it.
#![forbid(unsafe_code)]

pub mod added_browsers;
pub mod bridge_settings;
pub mod bridge_values;
pub mod browser_program;
pub mod caller;
pub mod configuration_watch;
pub mod manifests;
pub mod native_messaging;
pub mod observability;
pub mod registration;
pub mod relay;
