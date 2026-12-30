//! The crates whose packages hold no licence text, each looked at by a person.

/// One such crate. Its text is used only while the package holds none of its
/// own and names the same licence as when it was looked at.
#[derive(Debug, Clone, Copy)]
pub struct ReviewedText {
    pub crate_name: &'static str,
    /// The licence expression in the crate's manifest.
    pub licence: &'static str,
    pub text: &'static str,
}

/// The crates of the objc2 project, in <https://github.com/madsmtm/objc2>.
/// Each package names its licence in its manifest and leaves out the file.
/// The Rust project gives the same crates away with rustc, and its own list
/// of notices has no text for them either. Of the licences to choose from,
/// the MIT licence is taken. Looked at on 30 December 2026.
pub const REVIEWED_TEXTS: &[ReviewedText] = &[
    objc2_crate("block2", "MIT"),
    objc2_crate("objc2", "MIT"),
    objc2_crate("objc2-app-kit", "Zlib OR Apache-2.0 OR MIT"),
    objc2_crate("objc2-application-services", "Zlib OR Apache-2.0 OR MIT"),
    objc2_crate("objc2-core-foundation", "Zlib OR Apache-2.0 OR MIT"),
    objc2_crate("objc2-encode", "MIT"),
    objc2_crate("objc2-foundation", "MIT"),
];

const fn objc2_crate(crate_name: &'static str, licence: &'static str) -> ReviewedText {
    ReviewedText {
        crate_name,
        licence,
        text: OBJC2_TEXT,
    }
}

const OBJC2_TEXT: &str = "\
The package of this crate holds no licence file. Its manifest names the MIT
licence, whose text below is the file LICENSE-MIT.txt of the project, at
https://github.com/madsmtm/objc2, on 30 December 2026.

Copyright 2026 Mads Marquart

Permission is hereby granted, free of charge, to any
person obtaining a copy of this software and associated
documentation files (the \"Software\"), to deal in the
Software without restriction, including without
limitation the rights to use, copy, modify, merge,
publish, distribute, sublicense, and/or sell copies of
the Software, and to permit persons to whom the Software
is furnished to do so, subject to the following
conditions:

The above copyright notice and this permission notice
shall be included in all copies or substantial portions
of the Software.

THE SOFTWARE IS PROVIDED \"AS IS\", WITHOUT WARRANTY OF
ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED
TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A
PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT
SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY
CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION
OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR
IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER
DEALINGS IN THE SOFTWARE.
";
