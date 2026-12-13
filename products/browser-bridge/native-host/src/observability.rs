//! The host's log: one JSON object per line on standard error, which Chrome
//! and Edge write to their error log and Firefox to its Browser Console
//! (Plan record, browser reading, section 3). Standard output carries only
//! native messages. Like every tfii log, it names categories and never a
//! title, a URL, a path, an id or the extension's own text (section 21).

use serde_json::json;

use crate::caller::BrowserFamily;

/// The host refused to start, before it connected to anything.
#[must_use]
pub fn start_refused_line(category: &str) -> String {
    json!({"event": "native_host_start_refused", "category": category}).to_string()
}

/// The host started for this extension and is connecting to the daemon.
#[must_use]
pub fn started_line(family: BrowserFamily, browser_process_id_known: bool) -> String {
    let family_name = match family {
        BrowserFamily::Chromium => "chromium",
        BrowserFamily::Firefox => "firefox",
    };
    json!({
        "event": "native_host_started",
        "browser_family": family_name,
        "browser_process_id_known": browser_process_id_known,
    })
    .to_string()
}

/// The host could not reach the daemon.
#[must_use]
pub fn daemon_unreachable_line(category: &str) -> String {
    json!({"event": "native_host_daemon_unreachable", "category": category}).to_string()
}

/// The relay ended.
#[must_use]
pub fn ended_line(category: &str, orderly: bool) -> String {
    json!({"event": "native_host_ended", "category": category, "orderly": orderly}).to_string()
}

#[cfg(test)]
mod tests {
    use super::{ended_line, start_refused_line, started_line};
    use crate::caller::BrowserFamily;

    #[test]
    fn each_line_is_one_json_object_naming_its_event() {
        for line in [
            start_refused_line("caller_not_allowed"),
            started_line(BrowserFamily::Firefox, true),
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
