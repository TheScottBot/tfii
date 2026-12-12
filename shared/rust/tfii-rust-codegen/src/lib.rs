//! Generates `shared/rust/tfii-protocol/src/generated.rs` from the protocol
//! schema (WD5). The schema is checked first: every value in it must carry a
//! bound (datum 0.10), in a form the generated Rust enforces.

pub mod generate;
pub mod schema_rules;
