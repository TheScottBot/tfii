//! The host's log: one JSON object per line on standard error, which Chrome
//! and Edge write to their error log and Firefox to its Browser Console
//! (Plan record, browser reading, section 3). Standard output carries only
//! native messages. Like every tfii log, it names categories and never a
//! title, a URL, a path, an id or the extension's own text (section 21).

use serde_json::json;

use crate::browser_program::{BrowserRefusal, StartedBy};
use crate::caller::BrowserFamily;

/// The host refused to start, before it connected to anything. A browser it
/// does not know is one whoever builds tfii can add, so the line says where to
/// read how.
#[must_use]
pub fn start_refused_line(category: &str) -> String {
    let mut line = json!({"event": "native_host_start_refused", "category": category});
    if category == BrowserRefusal::NotABrowser.category() {
        line["see"] = json!("docs/TROUBLESHOOTING.md, Another browser");
    }
    line.to_string()
}

/// The host started for this extension and is connecting to the daemon, or
/// waiting for it. A wait is a normal start, so nothing more is written of it.
/// It says whether the browser's signature was checked, which a host without
/// a certificate does not do.
#[must_use]
pub fn started_line(
    family: BrowserFamily,
    started_by: StartedBy,
    browser_process_id_known: bool,
) -> String {
    let family_name = match family {
        BrowserFamily::Chromium => "chromium",
        BrowserFamily::Firefox => "firefox",
    };
    json!({
        "event": "native_host_started",
        "browser_family": family_name,
        "browser_process_id_known": browser_process_id_known,
        "browser_signature_checked": matches!(started_by, StartedBy::CheckedBrowser(_)),
    })
    .to_string()
}

/// The host could not reach the daemon, for a reason waiting does not mend.
#[must_use]
pub fn daemon_unreachable_line(category: &str) -> String {
    json!({"event": "native_host_daemon_unreachable", "category": category}).to_string()
}

/// What became of the last good copy when a file was applied.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LastGoodCopy {
    /// The file was accepted and copied.
    Written,
    /// The file was accepted, but the copy could not be written.
    NotWritten,
    /// The file is missing, and the copy was removed.
    Removed,
    /// The file is missing, but the copy could not be removed.
    NotRemoved,
}

/// Where the settings in force came from when a file was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LastGood {
    /// This host's own last good settings stay.
    Kept,
    /// This host had none, and applied the last good copy.
    Applied,
    /// There are no good settings: the extension keeps what it has.
    None,
}

/// The configuration file was read, or found missing, and its settings
/// are in force: how many host rules it holds, never which.
#[must_use]
pub fn configuration_applied_line(
    browser: &tfii_configuration::BrowserConfiguration,
    copy: LastGoodCopy,
) -> String {
    let copy_name = match copy {
        LastGoodCopy::Written => "written",
        LastGoodCopy::NotWritten => "not_written",
        LastGoodCopy::Removed => "removed",
        LastGoodCopy::NotRemoved => "not_removed",
    };
    json!({
        "event": "native_host_configuration_applied",
        "index_private_windows": browser.index_private_windows,
        "excluded_url_hosts": browser.excluded_url_hosts.len(),
        "last_good_copy": copy_name,
    })
    .to_string()
}

/// The configuration file was refused, and the last good settings stay in
/// force: the reason's category, its field and a host rule's position,
/// never a rule's text, which may say which bank the user uses.
#[must_use]
pub fn configuration_refused_line(
    problem: tfii_configuration::ConfigurationProblem,
    last_good: LastGood,
) -> String {
    let last_good_name = match last_good {
        LastGood::Kept => "kept",
        LastGood::Applied => "applied",
        LastGood::None => "none",
    };
    let mut line = json!({
        "event": "native_host_configuration_refused",
        "category": problem.category(),
        "last_good": last_good_name,
    });
    if let Some(field) = problem.field() {
        line["field"] = json!(field);
    }
    if let Some(position) = problem.position() {
        line["position"] = json!(position);
    }
    line.to_string()
}

/// The configuration file's place is not known, so the defaults stay in
/// force.
#[must_use]
pub fn configuration_unavailable_line(category: &str) -> String {
    json!({"event": "native_host_configuration_unavailable", "category": category}).to_string()
}

/// The relay ended.
#[must_use]
pub fn ended_line(category: &str, orderly: bool) -> String {
    json!({"event": "native_host_ended", "category": category, "orderly": orderly}).to_string()
}

#[cfg(test)]
mod tests {
    use super::{ended_line, start_refused_line, started_line};
    use crate::browser_program::{BrowserRefusal, StartedBy};
    use crate::caller::BrowserFamily;

    #[test]
    fn a_browser_that_is_not_known_is_told_where_to_read_how_to_add_it() {
        let guide = include_str!("../../../../docs/TROUBLESHOOTING.md");
        assert!(guide.contains("**Another browser.**") && guide.contains("mise run browser:add"));
        let line = start_refused_line(BrowserRefusal::NotABrowser.category());
        assert!(line.contains("docs/TROUBLESHOOTING.md, Another browser"));
        assert!(!start_refused_line("caller_not_allowed").contains("see"));
    }

    #[test]
    fn each_line_is_one_json_object_naming_its_event() {
        for line in [
            start_refused_line("caller_not_allowed"),
            started_line(BrowserFamily::Firefox, StartedBy::Unchecked, true),
            ended_line("extension_closed", true),
        ] {
            assert!(!line.contains('\n'));
            let parsed: serde_json::Value = serde_json::from_str(&line).expect("JSON");
            assert!(
                parsed["event"]
                    .as_str()
                    .is_some_and(|event| event.starts_with("native_host_"))
            );
        }
    }
}
