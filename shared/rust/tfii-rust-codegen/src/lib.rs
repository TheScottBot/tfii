//! Generates `shared/rust/tfii-protocol/src/generated.rs` from the protocol
//! schema (WD5). The schema is checked first: every value in it must carry a
//! bound (datum 0.10), in a form the generated Rust enforces. The schema reading
//! and test support the Swift and C# generators share live here too, so each
//! rule is written once (datum 0.7).

pub mod generate;
pub mod generator_testing;
pub mod schema_reading;
pub mod schema_rules;
