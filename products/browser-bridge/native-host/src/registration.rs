//! Where each browser looks for the host's manifest, and writing or removing
//! it for the current user (section 10). On macOS a manifest is a file in
//! each browser's own folder under the user's Application Support (Plan
//! record, browser reading, section 1); it is written only for a browser
//! whose profile folder is present, which for Firefox is `Firefox`, while
//! its manifest goes under `Mozilla`. On Windows a manifest is a file the
//! browser finds through a key under the user's own registry hive,
//! `HKEY_CURRENT_USER`, whose default value is the file's path; that needs
//! no administrator rights (section 15). The Windows locations follow each
//! browser's documentation and wait for experiment 14 (Appendix A).
//!
//! Nothing here runs when a browser starts the host: registering is a
//! separate command, run once by the user or by packaging (WE10, WE13).

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use crate::bridge_values::BridgeValues;
use crate::manifests::{ManifestError, SupportedBrowser};

/// Where one browser's manifest goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManifestPlacement {
    pub browser: SupportedBrowser,
    pub manifest_path: PathBuf,
    /// The browser's own folder, which must already exist for the manifest
    /// to be written: a browser that was never run here has none, and the
    /// host does not write manifests for browsers that are absent. This is
    /// where the browser keeps its profiles, which need not be the
    /// manifest's folder (Firefox on macOS).
    pub required_browser_folder: Option<PathBuf>,
    /// The key under `HKEY_CURRENT_USER` whose default value names the
    /// manifest (Windows).
    pub registry_key: Option<String>,
}

/// The placements on macOS, under the user's home directory.
#[must_use]
pub fn macos_placements(home_directory: &Path, values: &BridgeValues) -> Vec<ManifestPlacement> {
    let support = home_directory.join("Library").join("Application Support");
    let file_name = manifest_file_name(values);
    SupportedBrowser::ALL
        .into_iter()
        .map(|browser| {
            // The folder the browser reads manifests from, and the folder
            // whose presence shows it has run here. Firefox keeps its
            // profiles under `Firefox` but reads manifests under `Mozilla`,
            // which exists only to hold them, so it is made when needed.
            let (manifest_folder, browser_folder) = match browser {
                SupportedBrowser::Edge => {
                    let folder = support.join("Microsoft Edge");
                    (folder.clone(), folder)
                }
                SupportedBrowser::Chrome => {
                    let folder = support.join("Google").join("Chrome");
                    (folder.clone(), folder)
                }
                SupportedBrowser::Firefox => (support.join("Mozilla"), support.join("Firefox")),
            };
            ManifestPlacement {
                browser,
                manifest_path: manifest_folder
                    .join("NativeMessagingHosts")
                    .join(&file_name),
                required_browser_folder: Some(browser_folder),
                registry_key: None,
            }
        })
        .collect()
}

/// The placements on Windows, with each manifest file under the user's
/// local application data folder, for each browser whose profile folder is
/// there.
#[must_use]
pub fn windows_placements(
    local_application_data: &Path,
    roaming_application_data: &Path,
    values: &BridgeValues,
) -> Vec<ManifestPlacement> {
    let file_name = manifest_file_name(values);
    SupportedBrowser::ALL
        .into_iter()
        .map(|browser| {
            // Each browser's own profile folder: present once it has run for
            // this user, so no key is written for a browser that is absent.
            let (key_root, browser_folder) = match browser {
                SupportedBrowser::Edge => (
                    "Software\\Microsoft\\Edge",
                    local_application_data
                        .join("Microsoft")
                        .join("Edge")
                        .join("User Data"),
                ),
                SupportedBrowser::Chrome => (
                    "Software\\Google\\Chrome",
                    local_application_data
                        .join("Google")
                        .join("Chrome")
                        .join("User Data"),
                ),
                SupportedBrowser::Firefox => (
                    "Software\\Mozilla",
                    roaming_application_data.join("Mozilla").join("Firefox"),
                ),
            };
            ManifestPlacement {
                browser,
                manifest_path: local_application_data
                    .join("tfii")
                    .join("native-messaging")
                    .join(browser.name())
                    .join(&file_name),
                required_browser_folder: Some(browser_folder),
                registry_key: Some(format!(
                    "HKCU\\{key_root}\\NativeMessagingHosts\\{}",
                    values.native_host_name
                )),
            }
        })
        .collect()
}

fn manifest_file_name(values: &BridgeValues) -> String {
    format!("{}.json", values.native_host_name)
}

/// Where `reg.exe` is, under the system folder.
#[must_use]
pub fn registry_program(system_root: &Path) -> PathBuf {
    system_root.join("System32").join("reg.exe")
}

/// `reg.exe` in this system's folder, never found by search path, which a
/// file planted in the current folder could answer.
#[cfg(windows)]
fn system_registry_program() -> Result<PathBuf, RegistrationError> {
    let system_root = std::env::var_os("SystemRoot")
        .filter(|system_root| !system_root.is_empty())
        .ok_or(RegistrationError::SystemFolderUnknown)?;
    Ok(registry_program(Path::new(&system_root)))
}

/// The arguments to `reg.exe` that point a key's default value at a
/// manifest, replacing any earlier value.
#[must_use]
pub fn registry_add_arguments(registry_key: &str, manifest_path: &Path) -> Vec<OsString> {
    vec![
        OsString::from("add"),
        OsString::from(registry_key),
        OsString::from("/ve"),
        OsString::from("/t"),
        OsString::from("REG_SZ"),
        OsString::from("/d"),
        manifest_path.as_os_str().to_owned(),
        OsString::from("/f"),
    ]
}

/// The arguments to `reg.exe` that delete a key.
#[must_use]
pub fn registry_delete_arguments(registry_key: &str) -> Vec<OsString> {
    vec![
        OsString::from("delete"),
        OsString::from(registry_key),
        OsString::from("/f"),
    ]
}

/// What registering or unregistering did for one browser.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlacementOutcome {
    Written,
    /// The browser's folder does not exist, so the browser is not here.
    SkippedBrowserAbsent,
    Removed,
    AlreadyAbsent,
}

/// Why registering or unregistering stopped.
#[derive(Debug)]
pub enum RegistrationError {
    Manifest(ManifestError),
    Io {
        browser: SupportedBrowser,
        error: std::io::Error,
    },
    /// `reg.exe` could not be run or reported failure.
    RegistryCommandFailed {
        browser: SupportedBrowser,
    },
    /// A registry key on a platform without a registry.
    RegistryUnavailable,
    /// The folder the placements hang from is unknown.
    UserFolderUnknown,
    /// The host's own path could not be read.
    HostPathUnknown(std::io::Error),
    /// `%SystemRoot%` is not set, so `reg.exe` cannot be found safely.
    SystemFolderUnknown,
    /// Neither macOS nor Windows.
    UnsupportedPlatform,
}

impl std::fmt::Display for RegistrationError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Manifest(manifest_error) => write!(formatter, "{manifest_error}"),
            Self::Io { browser, error } => {
                write!(formatter, "{}: {error}", browser.name())
            }
            Self::RegistryCommandFailed { browser } => {
                write!(formatter, "{}: reg.exe did not succeed", browser.name())
            }
            Self::RegistryUnavailable => write!(formatter, "this platform has no registry"),
            Self::UserFolderUnknown => {
                write!(
                    formatter,
                    "the user's home or application data folder is not set"
                )
            }
            Self::HostPathUnknown(error) => {
                write!(formatter, "the host's own path could not be read: {error}")
            }
            Self::SystemFolderUnknown => write!(formatter, "SystemRoot is not set"),
            Self::UnsupportedPlatform => {
                write!(
                    formatter,
                    "manifests are registered on macOS and Windows only"
                )
            }
        }
    }
}

impl std::error::Error for RegistrationError {}

/// Writes each manifest, and on Windows points its key at it.
///
/// # Errors
///
/// At the first placement that fails; earlier ones stay written.
pub fn register(
    placements: &[ManifestPlacement],
    values: &BridgeValues,
    host_path: &Path,
) -> Result<Vec<(SupportedBrowser, PlacementOutcome)>, RegistrationError> {
    let mut outcomes = Vec::new();
    for placement in placements {
        let browser = placement.browser;
        let browser_absent = placement
            .required_browser_folder
            .as_ref()
            .is_some_and(|folder| !folder.is_dir());
        if browser_absent {
            outcomes.push((browser, PlacementOutcome::SkippedBrowserAbsent));
            continue;
        }
        let manifest = crate::manifests::manifest_for(browser.family(), values, host_path)
            .map_err(RegistrationError::Manifest)?;
        let io_failure = |error| RegistrationError::Io { browser, error };
        let manifest_text = format!("{manifest:#}\n");
        if let Some(manifest_folder) = placement.manifest_path.parent() {
            std::fs::create_dir_all(manifest_folder).map_err(io_failure)?;
        }
        // Written beside its final name and moved into place, so a browser
        // never reads half a manifest.
        let partial_path = placement.manifest_path.with_extension("json.partial");
        std::fs::write(&partial_path, manifest_text).map_err(io_failure)?;
        std::fs::rename(&partial_path, &placement.manifest_path).map_err(io_failure)?;
        if let Some(registry_key) = &placement.registry_key {
            run_registry_command(
                browser,
                &registry_add_arguments(registry_key, &placement.manifest_path),
            )?;
        }
        outcomes.push((browser, PlacementOutcome::Written));
    }
    Ok(outcomes)
}

/// Removes each manifest, and on Windows its key.
///
/// # Errors
///
/// At the first placement that fails.
pub fn unregister(
    placements: &[ManifestPlacement],
) -> Result<Vec<(SupportedBrowser, PlacementOutcome)>, RegistrationError> {
    let mut outcomes = Vec::new();
    for placement in placements {
        let browser = placement.browser;
        let mut removed = false;
        if let Some(registry_key) = &placement.registry_key
            && registry_key_exists(browser, registry_key)?
        {
            run_registry_command(browser, &registry_delete_arguments(registry_key))?;
            removed = true;
        }
        match std::fs::remove_file(&placement.manifest_path) {
            Ok(()) => removed = true,
            // A file standing where a folder of the path should be means
            // no manifest can be there either.
            Err(error)
                if matches!(
                    error.kind(),
                    std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory
                ) => {}
            Err(error) => return Err(RegistrationError::Io { browser, error }),
        }
        let outcome = if removed {
            PlacementOutcome::Removed
        } else {
            PlacementOutcome::AlreadyAbsent
        };
        outcomes.push((browser, outcome));
    }
    Ok(outcomes)
}

/// Runs `reg.exe` from the system folder, which every Windows install has, so no registry crate or
/// platform call is needed (section 3's unsafe allowlist).
#[cfg(windows)]
fn run_registry_command(
    browser: SupportedBrowser,
    arguments: &[OsString],
) -> Result<(), RegistrationError> {
    let status = std::process::Command::new(system_registry_program()?)
        .args(arguments)
        .stdout(std::process::Stdio::null())
        .status()
        .map_err(|_| RegistrationError::RegistryCommandFailed { browser })?;
    if status.success() {
        Ok(())
    } else {
        Err(RegistrationError::RegistryCommandFailed { browser })
    }
}

#[cfg(not(windows))]
fn run_registry_command(
    browser: SupportedBrowser,
    arguments: &[OsString],
) -> Result<(), RegistrationError> {
    let _ = (browser, arguments);
    Err(RegistrationError::RegistryUnavailable)
}

/// Whether a key exists, by `reg.exe query`, which succeeds only then.
#[cfg(windows)]
fn registry_key_exists(
    browser: SupportedBrowser,
    registry_key: &str,
) -> Result<bool, RegistrationError> {
    let status = std::process::Command::new(system_registry_program()?)
        .args(["query", registry_key])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map_err(|_| RegistrationError::RegistryCommandFailed { browser })?;
    Ok(status.success())
}

#[cfg(not(windows))]
fn registry_key_exists(
    browser: SupportedBrowser,
    registry_key: &str,
) -> Result<bool, RegistrationError> {
    let _ = (browser, registry_key);
    Err(RegistrationError::RegistryUnavailable)
}

#[cfg(test)]
mod tests {
    use std::ffi::OsString;
    use std::path::{Path, PathBuf};

    use super::{
        ManifestPlacement, macos_placements, registry_add_arguments, registry_delete_arguments,
        registry_program, windows_placements,
    };
    use crate::bridge_values::BridgeValues;
    use crate::manifests::SupportedBrowser;

    fn values() -> BridgeValues {
        BridgeValues::built_in().expect("valid")
    }

    fn manifest_file_name() -> String {
        format!("{}.json", values().native_host_name)
    }

    #[test]
    fn on_macos_each_browser_reads_its_own_per_user_folder() {
        let home = PathBuf::from("/Users/someone");
        let support = home.join("Library").join("Application Support");
        let expected =
            |browser, manifest_folder: PathBuf, browser_folder: PathBuf| ManifestPlacement {
                browser,
                manifest_path: manifest_folder
                    .join("NativeMessagingHosts")
                    .join(manifest_file_name()),
                required_browser_folder: Some(browser_folder),
                registry_key: None,
            };
        assert_eq!(
            macos_placements(&home, &values()),
            vec![
                expected(
                    SupportedBrowser::Edge,
                    support.join("Microsoft Edge"),
                    support.join("Microsoft Edge")
                ),
                expected(
                    SupportedBrowser::Chrome,
                    support.join("Google").join("Chrome"),
                    support.join("Google").join("Chrome")
                ),
                // Firefox keeps its profiles under `Firefox` but reads
                // manifests under `Mozilla`, which exists only to hold them.
                expected(
                    SupportedBrowser::Firefox,
                    support.join("Mozilla"),
                    support.join("Firefox")
                ),
            ]
        );
    }

    #[test]
    fn on_windows_each_browser_present_has_a_key_under_the_current_user_naming_its_own_file() {
        let local = PathBuf::from("C:\\Users\\someone\\AppData\\Local");
        let roaming = PathBuf::from("C:\\Users\\someone\\AppData\\Roaming");
        let host_name = values().native_host_name;
        let expected = |browser: SupportedBrowser, key_root: &str, browser_folder: PathBuf| {
            ManifestPlacement {
                browser,
                manifest_path: local
                    .join("tfii")
                    .join("native-messaging")
                    .join(browser.name())
                    .join(manifest_file_name()),
                required_browser_folder: Some(browser_folder),
                registry_key: Some(format!(
                    "HKCU\\{key_root}\\NativeMessagingHosts\\{host_name}"
                )),
            }
        };
        assert_eq!(
            windows_placements(&local, &roaming, &values()),
            vec![
                expected(
                    SupportedBrowser::Edge,
                    "Software\\Microsoft\\Edge",
                    local.join("Microsoft").join("Edge").join("User Data")
                ),
                expected(
                    SupportedBrowser::Chrome,
                    "Software\\Google\\Chrome",
                    local.join("Google").join("Chrome").join("User Data")
                ),
                expected(
                    SupportedBrowser::Firefox,
                    "Software\\Mozilla",
                    roaming.join("Mozilla").join("Firefox")
                ),
            ]
        );
    }

    #[test]
    fn reg_exe_is_run_from_the_system_folder_never_found_by_search_path() {
        let system_root = PathBuf::from("C:\\Windows");
        assert_eq!(
            registry_program(&system_root),
            system_root.join("System32").join("reg.exe")
        );
    }

    #[test]
    fn the_registry_commands_set_and_delete_the_keys_default_value_without_prompting() {
        let manifest = Path::new("C:\\tfii\\host.json");
        let as_text = |arguments: Vec<OsString>| -> Vec<String> {
            arguments
                .into_iter()
                .map(|argument| argument.to_string_lossy().into_owned())
                .collect()
        };
        assert_eq!(
            as_text(registry_add_arguments("HKCU\\Software\\Example", manifest)),
            [
                "add",
                "HKCU\\Software\\Example",
                "/ve",
                "/t",
                "REG_SZ",
                "/d",
                "C:\\tfii\\host.json",
                "/f"
            ]
        );
        assert_eq!(
            as_text(registry_delete_arguments("HKCU\\Software\\Example")),
            ["delete", "HKCU\\Software\\Example", "/f"]
        );
    }

    #[cfg(unix)]
    mod writing {
        use std::path::{Path, PathBuf};

        use super::super::{
            ManifestPlacement, PlacementOutcome, macos_placements, register, unregister,
        };
        use super::values;
        use crate::manifests::SupportedBrowser;

        /// Registers in a home whose only browser folder is Firefox's
        /// profile folder, as on a Mac where only Firefox has run.
        fn register_with_only_firefox(
            home: &Path,
        ) -> (
            PathBuf,
            Vec<ManifestPlacement>,
            Vec<(SupportedBrowser, PlacementOutcome)>,
        ) {
            let support = home.join("Library").join("Application Support");
            std::fs::create_dir_all(support.join("Firefox")).expect("made");
            let placements = macos_placements(home, &values());
            let host_path = home.join("tfii-browser-native-host");
            let outcomes = register(&placements, &values(), &host_path).expect("registered");
            (support, placements, outcomes)
        }

        #[test]
        fn manifests_go_only_to_browsers_present_and_unregistering_removes_them() {
            let scratch = tfii_provider_contract::fixtures::ScratchDirectory::new();
            let (support, placements, outcomes) = register_with_only_firefox(scratch.path());
            assert_eq!(
                outcomes,
                vec![
                    (
                        SupportedBrowser::Edge,
                        PlacementOutcome::SkippedBrowserAbsent
                    ),
                    (
                        SupportedBrowser::Chrome,
                        PlacementOutcome::SkippedBrowserAbsent
                    ),
                    (SupportedBrowser::Firefox, PlacementOutcome::Written),
                ]
            );
            assert!(!support.join("Microsoft Edge").exists());
            assert!(
                !support
                    .join("Firefox")
                    .join("NativeMessagingHosts")
                    .exists()
            );
            let firefox_manifest = &placements[2].manifest_path;
            let written: serde_json::Value =
                serde_json::from_slice(&std::fs::read(firefox_manifest).expect("written"))
                    .expect("JSON");
            assert_eq!(
                written["allowed_extensions"],
                serde_json::json!([values().firefox_extension_id])
            );
            assert_eq!(
                unregister(&placements).expect("unregistered"),
                vec![
                    (SupportedBrowser::Edge, PlacementOutcome::AlreadyAbsent),
                    (SupportedBrowser::Chrome, PlacementOutcome::AlreadyAbsent),
                    (SupportedBrowser::Firefox, PlacementOutcome::Removed),
                ]
            );
            assert!(!firefox_manifest.exists());
        }

        #[test]
        fn firefox_present_by_its_own_folder_gets_its_manifest_under_mozilla() {
            let scratch = tfii_provider_contract::fixtures::ScratchDirectory::new();
            let (support, placements, outcomes) = register_with_only_firefox(scratch.path());
            assert_eq!(
                outcomes[2],
                (SupportedBrowser::Firefox, PlacementOutcome::Written)
            );
            let firefox_manifest = support
                .join("Mozilla")
                .join("NativeMessagingHosts")
                .join(format!("{}.json", values().native_host_name));
            assert!(firefox_manifest.is_file());
            unregister(&placements).expect("unregistered");
            assert!(!firefox_manifest.exists());
        }

        /// A file where a manifest's folder would be means no manifest can
        /// be there, so unregistering finds it already absent rather than
        /// failing, and an uninstaller can finish (T10).
        #[test]
        fn unregistering_where_a_file_stands_in_a_manifests_folder_finds_it_already_absent() {
            let scratch = tfii_provider_contract::fixtures::ScratchDirectory::new();
            let support = scratch.path().join("Library").join("Application Support");
            std::fs::create_dir_all(&support).expect("made");
            std::fs::write(support.join("Mozilla"), "not a folder\n").expect("written");
            let placements = macos_placements(scratch.path(), &values());
            let outcomes = unregister(&placements).expect("unregistered");
            let firefox_outcome = outcomes
                .iter()
                .find(|(browser, _)| *browser == SupportedBrowser::Firefox)
                .map(|(_, outcome)| *outcome);
            assert_eq!(firefox_outcome, Some(PlacementOutcome::AlreadyAbsent));
            assert!(support.join("Mozilla").is_file());
        }
    }
}
