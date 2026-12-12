//! Generates `products/tfii-panel/Sources/TfiiProtocol/Generated.swift` from
//! the protocol schema (WD5, decision D1). No existing Swift generator keeps the
//! schema's strictness (finding WF9), so this one emits every type with its own
//! decoder: unknown keys refused, choices decoded by their discriminator, and
//! every bound enforced on decode and on construction.

pub mod generate;
mod objects;
mod prelude;
mod scalars;
mod swift_names;
