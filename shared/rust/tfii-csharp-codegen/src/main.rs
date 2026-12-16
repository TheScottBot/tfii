//! Prints the generated C# protocol types to standard output.
//!
//! Run from the repository root:
//!     cargo run --quiet --package tfii-csharp-codegen
//! The output is the committed
//! `products/tfii-panel-windows/src/Tfii.Protocol/Generated.cs`; the
//! generated drift check runs this and fails on any difference. No formatter
//! runs: the generator writes the finished layout, so the check needs no
//! .NET and runs on every machine with Rust.

use std::process::ExitCode;

use tfii_csharp_codegen::generate::generate_csharp;
use tfii_rust_codegen::schema_reading::read_checked_schema;

/// The protocol schema, from the repository root.
const SCHEMA_PATH: &str = "shared/protocol/tfii-protocol.schema.json";

fn main() -> ExitCode {
    match read_checked_schema(SCHEMA_PATH).and_then(|schema| generate_csharp(&schema)) {
        Ok(generated) => {
            print!("{generated}");
            ExitCode::SUCCESS
        }
        Err(failure) => {
            eprintln!("tfii-csharp-codegen: {failure}");
            ExitCode::FAILURE
        }
    }
}
