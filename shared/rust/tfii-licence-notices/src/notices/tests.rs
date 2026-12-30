use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use super::{CRATES_IO, CrateNotice, gather_notices, write_document};
use crate::linked_crates::LinkedCrate;
use crate::reviewed_texts::ReviewedText;

const REVIEWED: &[ReviewedText] = &[ReviewedText {
    crate_name: "bare",
    licence: "MIT",
    text: "looked at\n",
}];

/// A folder of packages, removed with it.
struct ScratchRegistry(PathBuf);

impl ScratchRegistry {
    fn new(test_name: &str) -> Self {
        let folder = std::env::temp_dir().join(format!(
            "tfii-licence-notices-{}-{test_name}",
            std::process::id()
        ));
        std::fs::create_dir_all(&folder).expect("a scratch folder");
        Self(folder)
    }

    /// Writes one package and gives its entry in cargo's metadata.
    fn package(
        &self,
        name: &str,
        licence: Option<&str>,
        files: &[(&str, &str)],
    ) -> serde_json::Value {
        let folder = self.0.join(name);
        std::fs::create_dir_all(&folder).expect("a package folder");
        for (file_name, contents) in files {
            let file_path = folder.join(file_name);
            std::fs::create_dir_all(file_path.parent().expect("a folder")).expect("its folder");
            std::fs::write(file_path, contents).expect("a package file");
        }
        serde_json::json!({
            "name": name,
            "version": "1.0.0",
            "source": CRATES_IO,
            "license": licence,
            "license_file": null,
            "manifest_path": folder.join("Cargo.toml"),
        })
    }
}

impl Drop for ScratchRegistry {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn gather(packages: &[serde_json::Value]) -> Result<Vec<CrateNotice>, String> {
    let linked_crates: BTreeSet<LinkedCrate> = packages
        .iter()
        .map(|package| LinkedCrate {
            name: package["name"].as_str().expect("a name").to_owned(),
            version: "1.0.0".to_owned(),
        })
        .collect();
    gather_notices(
        &linked_crates,
        &serde_json::json!({ "packages": packages }),
        REVIEWED,
    )
}

#[test]
fn every_licence_file_of_a_package_is_taken_and_nothing_else() {
    let registry = ScratchRegistry::new("files");
    let package = registry.package(
        "several",
        Some("MIT OR Apache-2.0"),
        &[
            ("LICENSE-MIT", "mit\r\nwords\n"),
            ("NOTICE", "notice"),
            ("COPYING.md", "copying"),
            ("vendored/LICENCE.txt", "inner"),
            ("LICENSE-EMPTY", " \n"),
            ("src/license.rs", "code"),
            ("README.md", "read me"),
        ],
    );
    let notices = gather(&[package]).expect("it has licences");
    let texts: Vec<(&str, &str)> = notices[0]
        .texts
        .iter()
        .map(|(file_name, text)| (file_name.as_str(), text.as_str()))
        .collect();
    let inner = Path::new("vendored").join("LICENCE.txt");
    assert_eq!(
        texts,
        [
            ("COPYING.md", "copying"),
            ("LICENSE-MIT", "mit\nwords"),
            ("NOTICE", "notice"),
            (inner.to_str().expect("a name"), "inner"),
        ]
    );
}

#[test]
fn a_licence_file_the_manifest_names_is_taken_whatever_it_is_called() {
    let registry = ScratchRegistry::new("named");
    let mut package = registry.package("named", None, &[("TERMS", "terms")]);
    package["license_file"] = "TERMS".into();
    let notices = gather(&[package]).expect("it has a licence");
    assert_eq!(notices[0].licence, "the text of its TERMS");
    assert_eq!(notices[0].texts, [("TERMS".to_owned(), "terms".to_owned())]);
}

#[test]
fn every_crate_without_a_text_is_named() {
    let registry = ScratchRegistry::new("missing");
    let failure = gather(&[
        registry.package("unknown", Some("MIT"), &[("README.md", "read me")]),
        registry.package("unlicensed", None, &[("LICENSE", "text")]),
    ])
    .expect_err("neither can be given away");
    assert!(
        failure.contains("unknown 1.0.0 holds no licence text"),
        "{failure}"
    );
    assert!(
        failure.contains("unlicensed 1.0.0 names no licence"),
        "{failure}"
    );
}

#[test]
fn a_reviewed_text_is_used_only_under_the_licence_looked_at() {
    let registry = ScratchRegistry::new("reviewed");
    let notices = gather(&[registry.package("bare", Some("MIT"), &[])]).expect("it was looked at");
    assert_eq!(notices[0].texts[0].1, "looked at");
    let failure = gather(&[registry.package("bare", Some("GPL-3.0"), &[])])
        .expect_err("its licence has changed");
    assert!(failure.contains("is now under GPL-3.0"), "{failure}");
    let own_text = registry.package("bare", Some("GPL-3.0"), &[("LICENSE", "own")]);
    assert_eq!(
        gather(&[own_text]).expect("it has its own")[0].texts[0].1,
        "own"
    );
}

#[test]
fn a_crate_from_elsewhere_or_unknown_to_cargo_is_refused() {
    let registry = ScratchRegistry::new("elsewhere");
    let mut package = registry.package("forked", Some("MIT"), &[("LICENSE", "text")]);
    package["source"] = "git+https://example.org/forked".into();
    let failure = gather(&[package]).expect_err("its source is not at crates.io");
    assert!(failure.contains("not crates.io"), "{failure}");

    let linked_crates = BTreeSet::from([LinkedCrate {
        name: "absent".to_owned(),
        version: "1.0.0".to_owned(),
    }]);
    let failure = gather_notices(
        &linked_crates,
        &serde_json::json!({ "packages": [] }),
        REVIEWED,
    )
    .expect_err("cargo does not know it");
    assert!(failure.contains("absent 1.0.0"), "{failure}");
}

#[test]
fn the_repositorys_own_crates_are_left_out() {
    let registry = ScratchRegistry::new("own");
    let mut package = registry.package("tfiid", Some("MIT"), &[]);
    package["source"] = serde_json::Value::Null;
    assert_eq!(gather(&[package]), Ok(Vec::new()));
}

#[test]
fn a_shared_text_is_written_once_and_an_mpl_crate_says_where_its_source_is() {
    let registry = ScratchRegistry::new("document");
    let document = write_document(
        &gather(&[
            registry.package("first", Some("MIT"), &[("LICENSE", "shared words")]),
            registry.package(
                "second",
                Some("MPL-2.0"),
                &[("LICENSE", "shared words"), ("NOTICE", "other words")],
            ),
        ])
        .expect("both have licences"),
    );
    assert_eq!(document.matches("shared words").count(), 1);
    assert!(document.contains("first 1.0.0\n    Licence: MIT\n"));
    assert!(document.contains("Texts: 1 (LICENSE), 2 (NOTICE)"));
    assert_eq!(document.matches("https://static.crates.io/").count(), 1);
    assert!(document.contains("https://static.crates.io/crates/second/second-1.0.0.crate"));
}
