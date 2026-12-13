//! The native messaging host manifests (section 10): one per browser
//! family, each allowing only this extension to start the host. Chromium
//! browsers read `allowed_origins`; Firefox reads `allowed_extensions` and
//! very likely refuses a manifest holding the other key, so the two are
//! never combined (Plan record, browser reading, section 1). The host's path
//! must be absolute in every browser on macOS, and is written absolute on
//! Windows too.

use std::path::Path;

use serde_json::{Value, json};

use crate::bridge_values::BridgeValues;
use crate::caller::BrowserFamily;

/// The browsers this delivery supports (section 10). Edge comes first, as
/// the browser in daily use on the author's Windows machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SupportedBrowser {
    Edge,
    Chrome,
    Firefox,
}

impl SupportedBrowser {
    pub const ALL: [Self; 3] = [Self::Edge, Self::Chrome, Self::Firefox];

    #[must_use]
    pub fn family(self) -> BrowserFamily {
        match self {
            Self::Edge | Self::Chrome => BrowserFamily::Chromium,
            Self::Firefox => BrowserFamily::Firefox,
        }
    }

    /// A lowercase name for logs, folders and messages.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Edge => "edge",
            Self::Chrome => "chrome",
            Self::Firefox => "firefox",
        }
    }
}

/// Why a manifest could not be made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ManifestError {
    /// A relative path would be resolved against the browser's own
    /// directory, or refused outright.
    HostPathNotAbsolute,
    /// JSON holds only text, and the path is not.
    HostPathNotText,
}

impl std::fmt::Display for ManifestError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::HostPathNotAbsolute => write!(formatter, "the host's path is not absolute"),
            Self::HostPathNotText => write!(formatter, "the host's path is not valid Unicode"),
        }
    }
}

impl std::error::Error for ManifestError {}

/// The manifest a browser family reads.
///
/// # Errors
///
/// When the host's path is relative or not text.
pub fn manifest_for(
    family: BrowserFamily,
    values: &BridgeValues,
    host_path: &Path,
) -> Result<Value, ManifestError> {
    if !host_path.is_absolute() {
        return Err(ManifestError::HostPathNotAbsolute);
    }
    let path_text = host_path.to_str().ok_or(ManifestError::HostPathNotText)?;
    let mut manifest = json!({
        "name": values.native_host_name,
        "description": values.native_host_description,
        "path": path_text,
        "type": "stdio",
    });
    let (allowing_key, allowed) = match family {
        BrowserFamily::Chromium => ("allowed_origins", values.chromium_origin()),
        BrowserFamily::Firefox => ("allowed_extensions", values.firefox_extension_id.clone()),
    };
    manifest[allowing_key] = json!([allowed]);
    Ok(manifest)
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use serde_json::json;

    use super::{ManifestError, SupportedBrowser, manifest_for};
    use crate::bridge_values::BridgeValues;
    use crate::caller::BrowserFamily;

    fn values() -> BridgeValues {
        BridgeValues::built_in().expect("valid")
    }

    #[cfg(unix)]
    fn absolute_host_path() -> PathBuf {
        PathBuf::from("/Applications/tfii/tfii-browser-native-host")
    }

    #[cfg(windows)]
    fn absolute_host_path() -> PathBuf {
        PathBuf::from("C:\\Users\\someone\\tfii\\tfii-browser-native-host.exe")
    }

    /// The whole manifest a family should get, whose one family specific
    /// key names the one caller allowed.
    fn expected_manifest(allowed_key: &str, allowed_caller: &str) -> serde_json::Value {
        let mut expected = json!({
            "name": values().native_host_name,
            "description": values().native_host_description,
            "path": absolute_host_path().to_str().expect("text"),
            "type": "stdio",
        });
        expected[allowed_key] = json!([allowed_caller]);
        expected
    }

    #[test]
    fn the_chromium_manifest_allows_exactly_this_extensions_origin() {
        let manifest =
            manifest_for(BrowserFamily::Chromium, &values(), &absolute_host_path()).expect("made");
        assert_eq!(
            manifest,
            expected_manifest("allowed_origins", &values().chromium_origin())
        );
    }

    #[test]
    fn the_firefox_manifest_allows_exactly_this_add_on_and_has_no_chromium_key() {
        let manifest =
            manifest_for(BrowserFamily::Firefox, &values(), &absolute_host_path()).expect("made");
        assert_eq!(
            manifest,
            expected_manifest("allowed_extensions", &values().firefox_extension_id)
        );
    }

    #[test]
    fn a_relative_host_path_is_refused_for_every_family() {
        for family in [BrowserFamily::Chromium, BrowserFamily::Firefox] {
            assert_eq!(
                manifest_for(family, &values(), Path::new("tfii-browser-native-host")),
                Err(ManifestError::HostPathNotAbsolute)
            );
        }
    }

    #[test]
    fn edge_and_chrome_read_the_chromium_manifest_and_firefox_its_own() {
        let families: Vec<_> = SupportedBrowser::ALL
            .iter()
            .map(|browser| (browser.name(), browser.family()))
            .collect();
        assert_eq!(
            families,
            vec![
                ("edge", BrowserFamily::Chromium),
                ("chrome", BrowserFamily::Chromium),
                ("firefox", BrowserFamily::Firefox),
            ]
        );
    }
}
