//! Generates `products/tfii-panel-windows/src/Tfii.Protocol/Generated.cs`
//! from the protocol schema (section 3, WD17). Like `tfii-swift-codegen`, it
//! emits every type with its own reader and writer rather than leaning on
//! a serialiser's attributes, so the strictness is the schema's and not the
//! library's: unknown and repeated keys refused, choices read by their
//! discriminator, and every bound checked on reading and on construction.
//!
//! It writes the finished layout itself and calls no formatter, so the
//! generated drift check runs on any machine with Rust, without .NET.

mod csharp_names;
pub mod generate;
mod objects;
mod prelude;
mod scalars;
mod shapes;
