//! Prints `src/variation_sequences.rs` as the vendored Unicode files in
//! `data/` give it:
//!
//! ```sh
//! cargo run --quiet --package tfii-displayable-text --example generate_variation_sequences \
//!     > shared/rust/tfii-displayable-text/src/variation_sequences.rs
//! ```

mod generator;

use std::io::Write as _;
use std::path::Path;
use std::process::ExitCode;

fn read(name: &str) -> Result<String, String> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("data")
        .join(name);
    std::fs::read_to_string(&path).map_err(|error| format!("{}: {error}", path.display()))
}

fn generate() -> Result<String, String> {
    let emoji = read("emoji-variation-sequences.txt")?;
    let standardized = read("StandardizedVariants.txt")?;
    let ideographic = read("IVD_Sequences.txt")?;
    generator::generated_source(&generator::UnicodeFiles {
        emoji: &emoji,
        standardized: &standardized,
        ideographic: &ideographic,
    })
}

fn main() -> ExitCode {
    match generate() {
        Ok(source) => {
            if std::io::stdout().write_all(source.as_bytes()).is_err() {
                return ExitCode::FAILURE;
            }
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("generate_variation_sequences: {error}");
            ExitCode::FAILURE
        }
    }
}
