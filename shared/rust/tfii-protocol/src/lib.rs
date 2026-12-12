//! Rust types generated from the tfii protocol schema, and the bounded codec
//! (section 11, WD4, WD5).

#![forbid(unsafe_code)]

pub mod bounded;

/// The protocol types, generated from `shared/protocol` by
/// `tfii-rust-codegen`. Never edited by hand.
///
/// Two lints are allowed here only, for code `typify` writes in its own style:
/// its `Display` impls name the formatter `f`, and its enums keep each
/// variant's fields inline, so one large variant sets every value's size.
#[allow(clippy::min_ident_chars, clippy::large_enum_variant)]
pub mod generated;

pub mod codec;
pub mod version;
