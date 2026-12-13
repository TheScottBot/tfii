//! The tfii command line client (section 12): a thin client over
//! `tfii-client`. It sends the user's text and ids to the daemon and prints
//! what comes back; matching, ranking, filters and context lines are the
//! daemon's (section 3), so nothing here parses a query or builds a line of
//! context.
#![forbid(unsafe_code)]

pub mod arguments;
pub mod command_outcome;
pub mod commands;
pub mod daemon_connector;
pub mod human_output;
pub mod machine_output;
pub mod summon_link;
pub mod terminal_text;
