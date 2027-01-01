//! Tree wide checks for the tfii repository (WE1).
//!
//! Each check keeps its decisions in a pure function that the tests reach
//! directly with planted violations (datum 0.4 and Part 3); `main.rs` only
//! gathers files and prints what these functions return.

pub mod commit_message;
pub mod dependency_direction;
pub mod duplicate_files;
pub mod generated_drift;
pub mod home_folders;
pub mod naming;
pub mod repository_rules;
pub mod required_documents;
pub mod rust_source_lexer;
pub mod tracked_files;
pub mod typography;
pub mod unsafe_allowlist;
pub mod violation;
