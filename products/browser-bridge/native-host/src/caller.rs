//! Which extension started the host (section 10: the host's manifest allows
//! only this extension). The browser enforces the manifest; the host checks
//! again from its arguments and refuses to start for any other caller, before
//! it connects to anything (WE8).
//!
//! Chromium browsers pass the caller's origin, `chrome-extension://ID/`, as
//! the first argument and may append more, such as `--parent-window` on
//! Windows or a reconnect command. Firefox passes exactly the manifest's
//! absolute path and then the add-on id (Plan record, browser reading,
//! section 2), and the host checks both.

use std::ffi::OsString;

use crate::bridge_values::BridgeValues;

/// The scheme every Chromium browser, Edge included, gives an extension's
/// origin.
const CHROMIUM_EXTENSION_SCHEME: &str = "chrome-extension://";

/// The browser family that started the host.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BrowserFamily {
    Chromium,
    Firefox,
}

/// Why the host refused to start.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CallerRefusal {
    /// No arguments at all: not started by a browser.
    NoArguments,
    /// An argument that is not UTF-8, which no browser passes.
    NotText,
    /// A Chromium origin other than this extension's.
    OtherChromiumExtension,
    /// A Firefox add-on id other than this extension's.
    OtherFirefoxExtension,
    /// Arguments in neither browser's form.
    Unrecognised,
}

impl CallerRefusal {
    /// The category logged for it.
    #[must_use]
    pub fn category(self) -> &'static str {
        match self {
            Self::NoArguments => "caller_without_arguments",
            Self::NotText => "caller_arguments_not_text",
            Self::OtherChromiumExtension | Self::OtherFirefoxExtension => "caller_not_allowed",
            Self::Unrecognised => "caller_unrecognised",
        }
    }
}

/// The calling browser's family, when the caller is this extension.
/// `arguments` leaves out the program's own name.
///
/// # Errors
///
/// When the caller is anything else.
pub fn identify_caller(
    arguments: &[OsString],
    values: &BridgeValues,
) -> Result<BrowserFamily, CallerRefusal> {
    let [first, rest @ ..] = arguments else {
        return Err(CallerRefusal::NoArguments);
    };
    let first = first.to_str().ok_or(CallerRefusal::NotText)?;
    if first.starts_with(CHROMIUM_EXTENSION_SCHEME) {
        // Compared whole, so a different case, a missing slash or a page
        // path is another origin, as the browser itself would treat it.
        return if first == values.chromium_origin() {
            Ok(BrowserFamily::Chromium)
        } else {
            Err(CallerRefusal::OtherChromiumExtension)
        };
    }
    // Firefox passes exactly two: the absolute path of this host's manifest,
    // whose file is named after the host, then the add-on id.
    let [add_on_id] = rest else {
        return Err(CallerRefusal::Unrecognised);
    };
    let manifest_path = std::path::Path::new(first);
    let expected_file_name = format!("{}.json", values.native_host_name);
    let is_this_hosts_manifest = manifest_path.is_absolute()
        && manifest_path
            .file_name()
            .is_some_and(|file_name| *file_name == *expected_file_name);
    if !is_this_hosts_manifest {
        return Err(CallerRefusal::Unrecognised);
    }
    let add_on_id = add_on_id.to_str().ok_or(CallerRefusal::NotText)?;
    if add_on_id == values.firefox_extension_id {
        Ok(BrowserFamily::Firefox)
    } else {
        Err(CallerRefusal::OtherFirefoxExtension)
    }
}

#[cfg(test)]
mod tests {
    use std::ffi::OsString;

    use super::{BrowserFamily, CallerRefusal, identify_caller};
    use crate::bridge_values::BridgeValues;

    fn arguments(texts: &[&str]) -> Vec<OsString> {
        texts.iter().map(OsString::from).collect()
    }

    fn values() -> BridgeValues {
        BridgeValues::built_in().expect("valid")
    }

    #[test]
    fn this_extensions_chromium_origin_is_accepted_whatever_follows_it() {
        let origin = values().chromium_origin();
        for extra in [
            &[][..],
            &["--parent-window=0"][..],
            &["--reconnect-command=e30="][..],
        ] {
            let mut given = vec![origin.as_str()];
            given.extend_from_slice(extra);
            assert_eq!(
                identify_caller(&arguments(&given), &values()),
                Ok(BrowserFamily::Chromium)
            );
        }
    }

    #[test]
    fn another_chromium_extension_is_refused() {
        let other = format!("chrome-extension://{}/", "b".repeat(32));
        assert_eq!(
            identify_caller(&arguments(&[&other]), &values()),
            Err(CallerRefusal::OtherChromiumExtension)
        );
    }

    #[test]
    fn this_extensions_origin_written_differently_is_refused() {
        let origin = values().chromium_origin();
        let without_slash = origin.trim_end_matches('/').to_owned();
        let upper = origin
            .to_uppercase()
            .replace("CHROME-EXTENSION", "chrome-extension");
        let with_path = format!("{origin}page.html");
        for variant in [without_slash, upper, with_path] {
            assert_eq!(
                identify_caller(&arguments(&[&variant]), &values()),
                Err(CallerRefusal::OtherChromiumExtension),
                "{variant}"
            );
        }
    }

    /// An absolute path to this host's manifest, as Firefox passes it.
    fn firefox_manifest_path(file_name: &str) -> String {
        if cfg!(windows) {
            format!("C:\\Users\\someone\\AppData\\Local\\tfii\\{file_name}")
        } else {
            format!("/Users/someone/Library/Application Support/Mozilla/{file_name}")
        }
    }

    fn this_manifest_path() -> String {
        firefox_manifest_path(&format!("{}.json", values().native_host_name))
    }

    #[test]
    fn this_extensions_firefox_add_on_id_is_accepted() {
        let firefox_id = values().firefox_extension_id;
        let given = arguments(&[&this_manifest_path(), &firefox_id]);
        assert_eq!(
            identify_caller(&given, &values()),
            Ok(BrowserFamily::Firefox)
        );
    }

    #[test]
    fn another_firefox_add_on_is_refused() {
        let given = arguments(&[&this_manifest_path(), "someone-else@example.org"]);
        assert_eq!(
            identify_caller(&given, &values()),
            Err(CallerRefusal::OtherFirefoxExtension)
        );
    }

    #[test]
    fn no_arguments_or_a_lone_path_is_refused() {
        assert_eq!(
            identify_caller(&[], &values()),
            Err(CallerRefusal::NoArguments)
        );
        assert_eq!(
            identify_caller(&arguments(&["/somewhere/host.json"]), &values()),
            Err(CallerRefusal::Unrecognised)
        );
    }

    #[test]
    fn this_add_on_id_after_anything_but_this_hosts_manifest_path_is_refused() {
        let firefox_id = values().firefox_extension_id;
        let other_manifest = firefox_manifest_path("someone.else.json");
        let relative = format!("{}.json", values().native_host_name);
        for first in ["", "not-a-path", relative.as_str(), other_manifest.as_str()] {
            assert_eq!(
                identify_caller(&arguments(&[first, &firefox_id]), &values()),
                Err(CallerRefusal::Unrecognised),
                "{first}"
            );
        }
        let with_more = arguments(&[&this_manifest_path(), &firefox_id, "extra"]);
        assert_eq!(
            identify_caller(&with_more, &values()),
            Err(CallerRefusal::Unrecognised)
        );
    }

    #[test]
    fn every_refusal_that_names_another_extension_is_logged_as_not_allowed() {
        assert_eq!(
            CallerRefusal::OtherChromiumExtension.category(),
            "caller_not_allowed"
        );
        assert_eq!(
            CallerRefusal::OtherFirefoxExtension.category(),
            "caller_not_allowed"
        );
    }
}
