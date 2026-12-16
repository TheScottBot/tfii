//! The configuration file of section 15: `configuration.json` in the `tfii`
//! folder of the user's Application Support folder on macOS and of the
//! user's roaming application data folder on Windows.
//!
//! The file is JSON, read strictly (`shared/configuration/README.md`, with
//! `tfii-configuration.schema.json` as the one statement of its names and
//! bounds): every object is closed, every value has a type and a bound, and
//! a file broken in any way is refused whole, with a reason that names the
//! field and never quotes the file. A missing file is no error: it means the
//! defaults. The file is a trust boundary (section 22), so nothing in it is
//! repaired.
//!
//! For now the file holds the browser bridge's two settings: whether private
//! windows are indexed, and the URL hosts never indexed.
#![forbid(unsafe_code)]

mod host_rule;
mod problem;
mod strict_json;

use std::io::Read;
use std::path::{Path, PathBuf};

pub use host_rule::host_rule_problem;
pub use problem::{ConfigurationProblem, HostRuleProblem};

/// The folder the file is in, inside the platform's folder for it.
pub const FOLDER_NAME: &str = "tfii";

/// The file's name.
pub const FILE_NAME: &str = "configuration.json";

/// The only format version there is.
pub const FORMAT_VERSION: u64 = 1;

/// The largest file read, checked before parsing; the schema's
/// `x-tfii-max-file-bytes`.
pub const MAXIMUM_FILE_BYTES: usize = 65_536;

/// The most host rules the file may hold; the schema's `maxItems`.
pub const MAXIMUM_EXCLUDED_URL_HOSTS: usize = 256;

/// The longest host rule, in Unicode scalars; the schema's `maxLength`, and
/// the longest a host name may be.
pub const MAXIMUM_HOST_RULE_SCALARS: usize = 253;

/// Everything the file decides. Each field not written takes its default.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Configuration {
    pub browser: BrowserConfiguration,
}

/// The browser bridge's settings (section 10).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BrowserConfiguration {
    /// Whether private and incognito windows are indexed; off by default.
    pub index_private_windows: bool,
    /// Hosts whose tabs are never indexed, each matching itself and every
    /// subdomain, written in Unicode or punycode; none by default.
    pub excluded_url_hosts: Vec<String>,
}

/// The file's path under a macOS home folder:
/// `~/Library/Application Support/tfii/configuration.json`.
#[must_use]
pub fn macos_configuration_path(home: &Path) -> PathBuf {
    home.join("Library")
        .join("Application Support")
        .join(FOLDER_NAME)
        .join(FILE_NAME)
}

/// The file's path under a Windows roaming application data folder
/// (`%APPDATA%`): `%APPDATA%\tfii\configuration.json`.
#[must_use]
pub fn windows_configuration_path(roaming_application_data: &Path) -> PathBuf {
    roaming_application_data.join(FOLDER_NAME).join(FILE_NAME)
}

/// Why the file's path is not known.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PathUnknown {
    /// The variable naming the user's folder is not set, or is empty.
    UserFolderUnknown,
    /// The platform has no configuration folder in this delivery.
    UnsupportedPlatform,
}

impl PathUnknown {
    /// The category logged for it.
    #[must_use]
    pub fn category(self) -> &'static str {
        match self {
            Self::UserFolderUnknown => "user_folder_unknown",
            Self::UnsupportedPlatform => "unsupported_platform",
        }
    }
}

#[cfg(any(target_os = "macos", windows))]
fn user_folder(variable: &str) -> Result<PathBuf, PathUnknown> {
    std::env::var_os(variable)
        .filter(|folder| !folder.is_empty())
        .map(PathBuf::from)
        .ok_or(PathUnknown::UserFolderUnknown)
}

/// The file's path for the user running this process: from `HOME` on
/// macOS, from `APPDATA` on Windows.
///
/// # Errors
///
/// When the variable is not set or empty, or on another platform.
pub fn configuration_path_for_current_user() -> Result<PathBuf, PathUnknown> {
    #[cfg(target_os = "macos")]
    return user_folder("HOME").map(|home| macos_configuration_path(&home));
    #[cfg(windows)]
    return user_folder("APPDATA").map(|roaming| windows_configuration_path(&roaming));
    #[cfg(not(any(target_os = "macos", windows)))]
    Err(PathUnknown::UnsupportedPlatform)
}

/// Reads and checks the file at `path`, as [`read_configuration_bytes`]
/// reads it. A file that does not exist gives the defaults.
///
/// # Errors
///
/// When the file exists and is refused, with the reason.
pub fn read_configuration(path: &Path) -> Result<Configuration, ConfigurationProblem> {
    match read_configuration_bytes(path)? {
        Some(bytes) => parse_configuration(&bytes),
        None => Ok(Configuration::default()),
    }
}

const THE_FILE: &str = "the file";
const BROWSER: &str = "browser";
const INDEX_PRIVATE_WINDOWS: &str = "index_private_windows";
const EXCLUDED_URL_HOSTS: &str = "excluded_url_hosts";

/// The name of the copy of the last file accepted, kept beside the file so
/// the last good configuration outlives the process that read it.
pub const LAST_GOOD_FILE_NAME: &str = "configuration.last-good.json";

/// The last good copy's path: [`LAST_GOOD_FILE_NAME`] beside the file.
#[must_use]
pub fn last_good_path(configuration_path: &Path) -> PathBuf {
    configuration_path.with_file_name(LAST_GOOD_FILE_NAME)
}

/// Writes the bytes of a file just accepted as the last good copy, whole:
/// to a temporary name in the same folder, readable and writable by the
/// user alone on Unix, then renamed over the copy, so a reader never sees
/// half of it.
///
/// # Errors
///
/// When the copy cannot be written or renamed; the temporary file is then
/// removed.
pub fn write_last_good(configuration_path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let copy = last_good_path(configuration_path);
    let temporary = configuration_path.with_file_name(format!(
        ".{LAST_GOOD_FILE_NAME}.{}.partial",
        std::process::id()
    ));
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let written = options.open(&temporary).and_then(|mut file| {
        file.write_all(bytes)?;
        file.sync_all()
    });
    let renamed = written.and_then(|()| std::fs::rename(&temporary, &copy));
    if renamed.is_err() {
        let _ = std::fs::remove_file(&temporary);
    }
    renamed
}

/// Removes the last good copy; a copy that is not there is no error.
///
/// # Errors
///
/// When it is there and cannot be removed.
pub fn remove_last_good(configuration_path: &Path) -> std::io::Result<()> {
    match std::fs::remove_file(last_good_path(configuration_path)) {
        Err(io_error) if io_error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        removed => removed,
    }
}

/// `O_NONBLOCK`, so opening a FIFO never waits for a writer. The standard
/// library names no flag, and the values are fixed by each platform's ABI.
#[cfg(any(target_os = "linux", target_os = "android"))]
const OPEN_WITHOUT_WAITING: i32 = 0o4000;
#[cfg(all(unix, not(any(target_os = "linux", target_os = "android"))))]
const OPEN_WITHOUT_WAITING: i32 = 0x0004;

/// The file's bytes, `None` when it does not exist, a link to nothing
/// included. The file is opened without waiting, then the opened file, not
/// the path, is checked to be a regular file, so nothing swapped in between
/// is read; then at most one byte past the bound is read.
///
/// # Errors
///
/// When it is not a readable regular file within the bound.
pub fn read_configuration_bytes(path: &Path) -> Result<Option<Vec<u8>>, ConfigurationProblem> {
    let mut options = std::fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::custom_flags(&mut options, OPEN_WITHOUT_WAITING);
    let mut file = match options.open(path) {
        Ok(file) => file,
        Err(io_error) if io_error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err(ConfigurationProblem::Unreadable),
    };
    // On Windows this reads the opened handle's own type.
    if !file.metadata().is_ok_and(|metadata| metadata.is_file()) {
        return Err(ConfigurationProblem::Unreadable);
    }
    read_bounded(&mut file).map(Some)
}

/// Reads at most one byte past [`MAXIMUM_FILE_BYTES`], so an oversized
/// file is refused before it is copied.
///
/// # Errors
///
/// When the reader fails, or holds more than the bound.
pub fn read_bounded(reader: &mut impl Read) -> Result<Vec<u8>, ConfigurationProblem> {
    let mut bytes = Vec::new();
    let limit = u64::try_from(MAXIMUM_FILE_BYTES + 1).unwrap_or(u64::MAX);
    reader
        .take(limit)
        .read_to_end(&mut bytes)
        .map_err(|_| ConfigurationProblem::Unreadable)?;
    if bytes.len() > MAXIMUM_FILE_BYTES {
        return Err(ConfigurationProblem::TooLarge);
    }
    Ok(bytes)
}

/// Checks the file's bytes, in the order `shared/configuration/README.md`
/// gives: size, encoding, JSON with no repeated name, the version, then
/// every name and value.
///
/// # Errors
///
/// When the file is refused, with the reason.
pub fn parse_configuration(bytes: &[u8]) -> Result<Configuration, ConfigurationProblem> {
    if bytes.len() > MAXIMUM_FILE_BYTES {
        return Err(ConfigurationProblem::TooLarge);
    }
    if bytes.starts_with(b"\xEF\xBB\xBF") {
        return Err(ConfigurationProblem::ByteOrderMark);
    }
    let text = std::str::from_utf8(bytes).map_err(|_| ConfigurationProblem::NotUtf8)?;
    let document = match serde_json::from_str::<strict_json::StrictValue>(text) {
        Ok(strict_json::StrictValue(document)) => document,
        Err(json_error) => {
            let (line, column) = (json_error.line(), json_error.column());
            return Err(
                if json_error
                    .to_string()
                    .starts_with(strict_json::DUPLICATE_NAME)
                {
                    ConfigurationProblem::DuplicateName { line, column }
                } else {
                    ConfigurationProblem::NotJson { line, column }
                },
            );
        }
    };
    let serde_json::Value::Object(document) = document else {
        return Err(ConfigurationProblem::NotAnObject { field: THE_FILE });
    };
    let version = document
        .get("format_version")
        .ok_or(ConfigurationProblem::VersionMissing)?;
    #[allow(clippy::float_cmp, reason = "1 is exact in every float")]
    let is_version_one = version.as_f64() == Some(1.0);
    if !is_version_one {
        return Err(ConfigurationProblem::VersionUnsupported);
    }
    only_names(&document, &["format_version", BROWSER], THE_FILE)?;
    let browser = match document.get(BROWSER) {
        None => BrowserConfiguration::default(),
        Some(serde_json::Value::Object(browser)) => browser_configuration(browser)?,
        Some(_) => return Err(ConfigurationProblem::NotAnObject { field: BROWSER }),
    };
    Ok(Configuration { browser })
}

fn only_names(
    object: &serde_json::Map<String, serde_json::Value>,
    names: &[&str],
    within: &'static str,
) -> Result<(), ConfigurationProblem> {
    if object.keys().all(|name| names.contains(&name.as_str())) {
        Ok(())
    } else {
        Err(ConfigurationProblem::UnknownName { within })
    }
}

fn browser_configuration(
    browser: &serde_json::Map<String, serde_json::Value>,
) -> Result<BrowserConfiguration, ConfigurationProblem> {
    only_names(
        browser,
        &[INDEX_PRIVATE_WINDOWS, EXCLUDED_URL_HOSTS],
        BROWSER,
    )?;
    let index_private_windows = match browser.get(INDEX_PRIVATE_WINDOWS) {
        None => false,
        Some(serde_json::Value::Bool(index)) => *index,
        Some(_) => {
            return Err(ConfigurationProblem::WrongType {
                field: "browser.index_private_windows",
                expected: "true or false",
            });
        }
    };
    let rules = match browser.get(EXCLUDED_URL_HOSTS) {
        None => {
            return Ok(BrowserConfiguration {
                index_private_windows,
                excluded_url_hosts: Vec::new(),
            });
        }
        Some(serde_json::Value::Array(rules)) => rules,
        Some(_) => {
            return Err(ConfigurationProblem::WrongType {
                field: "browser.excluded_url_hosts",
                expected: "a list",
            });
        }
    };
    if rules.len() > MAXIMUM_EXCLUDED_URL_HOSTS {
        return Err(ConfigurationProblem::TooManyHostRules);
    }
    let excluded_url_hosts = rules
        .iter()
        .enumerate()
        .map(|(index, rule)| {
            let refused = |problem| ConfigurationProblem::HostRule {
                position: index + 1,
                problem,
            };
            let rule = rule.as_str().ok_or(refused(HostRuleProblem::NotText))?;
            match host_rule_problem(rule) {
                Some(problem) => Err(refused(problem)),
                None => Ok(rule.to_owned()),
            }
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(BrowserConfiguration {
        index_private_windows,
        excluded_url_hosts,
    })
}
