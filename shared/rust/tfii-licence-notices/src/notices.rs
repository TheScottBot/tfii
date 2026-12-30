//! The document itself: every linked crate with its licence and the texts its
//! package holds, each text written once however many crates share it.

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::path::Path;

use crate::linked_crates::LinkedCrate;
use crate::reviewed_texts::ReviewedText;

/// How the source of a crate from crates.io is named in `cargo metadata`.
const CRATES_IO: &str = "registry+https://github.com/rust-lang/crates.io-index";

/// What the names of licence and notice files begin with, in small letters.
const LICENCE_FILE_NAMES: &[&str] = &[
    "license",
    "licence",
    "copying",
    "copyright",
    "notice",
    "unlicense",
];

/// One crate from crates.io with its licence texts, each with its file's name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CrateNotice {
    pub linked_crate: LinkedCrate,
    pub licence: String,
    pub texts: Vec<(String, String)>,
}

/// Finds the texts of every linked crate that is not this repository's own,
/// given `cargo metadata`'s output.
///
/// # Errors
///
/// Returns every crate that has no licence or no text, comes from elsewhere
/// than crates.io, or is not in the metadata.
pub fn gather_notices(
    linked_crates: &BTreeSet<LinkedCrate>,
    metadata: &serde_json::Value,
    reviewed_texts: &[ReviewedText],
) -> Result<Vec<CrateNotice>, String> {
    let packages = metadata["packages"]
        .as_array()
        .ok_or("cargo metadata has no packages array")?;
    let mut notices = Vec::new();
    let mut problems = Vec::new();
    for linked_crate in linked_crates {
        let found = packages.iter().find(|package| {
            package["name"] == linked_crate.name.as_str()
                && package["version"] == linked_crate.version.as_str()
        });
        let outcome = match found {
            None => Err("is not in cargo metadata".to_owned()),
            // One of the repository's own, under the licence beside this.
            Some(package) if package["source"].is_null() => continue,
            Some(package) => notice_of(linked_crate, package, reviewed_texts),
        };
        match outcome {
            Ok(notice) => notices.push(notice),
            Err(problem) => problems.push(format!(
                "{} {} {problem}",
                linked_crate.name, linked_crate.version
            )),
        }
    }
    if problems.is_empty() {
        Ok(notices)
    } else {
        Err(problems.join("\n"))
    }
}

fn notice_of(
    linked_crate: &LinkedCrate,
    package: &serde_json::Value,
    reviewed_texts: &[ReviewedText],
) -> Result<CrateNotice, String> {
    if package["source"] != CRATES_IO {
        return Err(format!("comes from {}, not crates.io", package["source"]));
    }
    let manifest_path = package["manifest_path"]
        .as_str()
        .ok_or("has no manifest path")?;
    let package_folder = Path::new(manifest_path).parent().ok_or("has no folder")?;
    let named_file = package["license_file"].as_str();
    let licence = match (package["license"].as_str(), named_file) {
        (Some(licence), _) => licence.to_owned(),
        (None, Some(file_name)) => format!("the text of its {file_name}"),
        (None, None) => return Err("names no licence".to_owned()),
    };
    let mut texts = Vec::new();
    collect_licence_files(package_folder, package_folder, named_file, &mut texts)?;
    texts.sort();
    if texts.is_empty() {
        let reviewed = reviewed_texts
            .iter()
            .find(|reviewed| reviewed.crate_name == linked_crate.name)
            .ok_or("holds no licence text, and none was looked at for it in reviewed_texts.rs")?;
        if reviewed.licence != licence {
            return Err(format!(
                "holds no licence text, and is now under {licence}, where {} was looked at in reviewed_texts.rs",
                reviewed.licence
            ));
        }
        texts.push((
            "no file of its own".to_owned(),
            reviewed.text.trim_end().to_owned(),
        ));
    }
    Ok(CrateNotice {
        linked_crate: linked_crate.clone(),
        licence,
        texts,
    })
}

/// Reads every licence file in a package, in its inner folders too, where the
/// licence of code taken from elsewhere is kept.
fn collect_licence_files(
    package_folder: &Path,
    folder: &Path,
    named_file: Option<&str>,
    texts: &mut Vec<(String, String)>,
) -> Result<(), String> {
    let unreadable = |place: &Path, error: std::io::Error| {
        format!("cannot be read at {}: {error}", place.display())
    };
    for entry in std::fs::read_dir(folder).map_err(|error| unreadable(folder, error))? {
        let entry_path = entry.map_err(|error| unreadable(folder, error))?.path();
        if entry_path.is_dir() {
            collect_licence_files(package_folder, &entry_path, named_file, texts)?;
            continue;
        }
        let relative_path = entry_path
            .strip_prefix(package_folder)
            .map_err(|error| format!("holds a file outside its folder: {error}"))?;
        let is_named = named_file.is_some_and(|name| Path::new(name) == relative_path);
        if is_named || is_licence_file(&entry_path) {
            let contents =
                std::fs::read(&entry_path).map_err(|error| unreadable(&entry_path, error))?;
            let text = String::from_utf8_lossy(&contents)
                .replace("\r\n", "\n")
                .trim_end()
                .to_owned();
            if !text.trim().is_empty() {
                texts.push((relative_path.display().to_string(), text));
            }
        }
    }
    Ok(())
}

/// By its name, unless it is source code that happens to be called so.
fn is_licence_file(file_path: &Path) -> bool {
    let is_source = file_path
        .extension()
        .is_some_and(|extension| extension == "rs");
    let file_name = file_path
        .file_name()
        .map_or_default(|name| name.to_string_lossy().to_lowercase());
    !is_source
        && LICENCE_FILE_NAMES
            .iter()
            .any(|beginning| file_name.starts_with(beginning))
}

/// Writes the document.
#[must_use]
pub fn write_document(notices: &[CrateNotice]) -> String {
    let mut distinct_texts: Vec<&str> = Vec::new();
    let mut document = "Third party licences\n\n\
        The programs of tfii for macOS hold the Rust crates below, unchanged, each\n\
        under its own licence. The number of each licence text says where it is\n\
        further down; a text that several crates share is there once. tfii itself is\n\
        under the licence in LICENSE, the fonts and data it holds are listed in\n\
        THIRD_PARTY_NOTICES.md, and Rust's own library is covered by\n\
        RUST_STANDARD_LIBRARY_LICENCES.html, as the Rust project gives it.\n\n"
        .to_owned();
    for notice in notices {
        let LinkedCrate { name, version } = &notice.linked_crate;
        let numbered_texts: Vec<String> = notice
            .texts
            .iter()
            .map(|(file_name, text)| {
                let position = distinct_texts
                    .iter()
                    .position(|known_text| known_text == text)
                    .unwrap_or_else(|| {
                        distinct_texts.push(text);
                        distinct_texts.len() - 1
                    });
                format!("{} ({file_name})", position + 1)
            })
            .collect();
        // Writing to a string cannot fail.
        let _ = writeln!(document, "{name} {version}");
        let _ = writeln!(document, "    Licence: {}", notice.licence);
        let _ = writeln!(
            document,
            "    From: https://crates.io/crates/{name}/{version}"
        );
        if notice.licence.contains("MPL-2.0") {
            let _ = writeln!(
                document,
                "    Its source code, which the MPL-2.0 gives you a right to, is at\n    \
                 https://static.crates.io/crates/{name}/{name}-{version}.crate"
            );
        }
        let _ = writeln!(document, "    Texts: {}\n", numbered_texts.join(", "));
    }
    for (index, text) in distinct_texts.iter().enumerate() {
        let _ = writeln!(
            document,
            "{}\nText {}\n\n{text}\n",
            "=".repeat(72),
            index + 1
        );
    }
    document
}

#[cfg(test)]
mod tests;
