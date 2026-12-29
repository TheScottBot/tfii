//! The settings the host gives the extension: the browser part of the
//! configuration file (section 15), and, while the file is refused, why.
//! This is the one message of the host's own on the native port; the
//! extension never sends it and the daemon never sees it.
//!
//! ```json
//! {"jsonrpc": "2.0", "method": "bridge.settings", "params": {
//!   "version": {"major": 1, "minor": 0},
//!   "index_private_windows": false,
//!   "excluded_url_hosts": ["bank.example"],
//!   "configuration_problem": "browser.excluded_url_hosts: rule 2 is empty"}}
//! ```
//!
//! The method and version come from `bridge-values.json`, as the
//! extension's do. `configuration_problem` is there only while the file is
//! refused; it names the field and a rule's position, never a rule. When
//! the file is refused and this host has no good settings, from the file or
//! from the last good copy, the message holds the reason and no settings,
//! and the extension keeps the good settings it has or, with none, reports
//! nothing.

use serde_json::json;
use tfii_configuration::BrowserConfiguration;

use crate::bridge_values::BridgeValues;

/// The settings in force, and why the file was last refused, if it was.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BridgeSettings {
    /// `None` while this host has had no good settings.
    pub browser: Option<BrowserConfiguration>,
    pub configuration_problem: Option<String>,
}

/// How the settings message is named and versioned.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SettingsChannel {
    pub method: String,
    pub major_version: u32,
    pub minor_version: u32,
}

impl SettingsChannel {
    /// The channel the bridge's values name.
    #[must_use]
    pub fn from_values(values: &BridgeValues) -> Self {
        Self {
            method: values.settings_message_method.clone(),
            major_version: values.settings_message_major_version,
            minor_version: values.settings_message_minor_version,
        }
    }
}

impl BridgeSettings {
    /// The defaults, as a missing file gives them.
    #[must_use]
    pub fn defaults() -> Self {
        Self {
            browser: Some(BrowserConfiguration::default()),
            configuration_problem: None,
        }
    }

    /// No good settings, and no reason yet: before the first look.
    #[must_use]
    pub fn none_yet() -> Self {
        Self {
            browser: None,
            configuration_problem: None,
        }
    }

    /// The settings message, as the JSON of one native message.
    #[must_use]
    pub fn message(&self, channel: &SettingsChannel) -> Vec<u8> {
        let mut params = json!({
            "version": {"major": channel.major_version, "minor": channel.minor_version},
        });
        if let Some(browser) = &self.browser {
            params["index_private_windows"] = json!(browser.index_private_windows);
            params["excluded_url_hosts"] = json!(browser.excluded_url_hosts);
        }
        if let Some(problem) = &self.configuration_problem {
            params["configuration_problem"] = json!(problem);
        }
        json!({"jsonrpc": "2.0", "method": channel.method, "params": params})
            .to_string()
            .into_bytes()
    }
}
