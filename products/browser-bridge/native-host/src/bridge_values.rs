//! The bridge's own values, held once in
//! `products/browser-bridge/bridge-values.json` (datum 0.7). The host reads
//! them here, at build time, and the extension's generator turns the same
//! file into TypeScript, so the extension and the host can never disagree on
//! the extension's ids, the host's name, the provider id or the native
//! message bound.

use serde::Deserialize;

/// The file, as built into the host.
pub const BRIDGE_VALUES_JSON: &str = include_str!("../../bridge-values.json");

/// The most bytes one native message may carry from a host to a browser in
/// every supported browser: Chrome, Edge and Firefox each document 1 MB, and
/// their sources use 1024 * 1024 (Plan record, browser reading, section 3).
pub const BROWSER_NATIVE_MESSAGE_LIMIT_BYTES: usize = 1024 * 1024;

/// The bridge's values.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BridgeValues {
    /// The provider id the extension says hello with, enabled in the daemon.
    pub provider_id: String,
    pub provider_display_name: String,
    pub window_kind: String,
    pub window_kind_display_name: String,
    pub tab_kind: String,
    pub tab_kind_display_name: String,
    /// The bound on one native message, in either direction.
    pub maximum_native_message_bytes: usize,
    /// How long the extension tries to focus before it answers `failed`
    /// itself, inside the daemon's focus timeout.
    pub focus_answer_deadline_milliseconds: u64,
    /// How long the extension and the host wait for the daemon to answer
    /// the hello before they give up on the session.
    pub welcome_deadline_milliseconds: u64,
    /// The method of the one message the host itself sends the extension:
    /// the settings from the configuration file (section 15). The daemon
    /// never sees it.
    pub settings_message_method: String,
    /// The settings message's version, as the protocol's: the extension
    /// refuses a major version it does not know.
    pub settings_message_major_version: u32,
    pub settings_message_minor_version: u32,
    pub extension_version: String,
    /// The name the browsers look the host up by.
    pub native_host_name: String,
    pub native_host_description: String,
    /// The Firefox add-on id, set in the Firefox manifest's
    /// `browser_specific_settings`.
    pub firefox_extension_id: String,
    /// The Chromium extension id, derived from `chromium_public_key`.
    pub chromium_extension_id: String,
    /// The public half of the key that fixes the Chromium extension id.
    /// The private half was never kept: an unpacked extension needs only the
    /// public key, and a store would issue its own.
    pub chromium_public_key: String,
}

/// Why the built in values are unusable. Each is a build mistake, caught by
/// this crate's tests, and reported by name if it ever ships.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BridgeValuesError {
    Unparseable,
    NativeHostNameInvalid,
    ChromiumExtensionIdInvalid,
    FirefoxExtensionIdInvalid,
    NativeMessageBoundInvalid,
    ProviderValueEmpty,
    FocusDeadlineInvalid,
    WelcomeDeadlineInvalid,
    SettingsMessageInvalid,
}

impl BridgeValuesError {
    /// The category logged for it.
    #[must_use]
    pub fn category(self) -> &'static str {
        match self {
            Self::Unparseable => "bridge_values_unparseable",
            Self::NativeHostNameInvalid => "native_host_name_invalid",
            Self::ChromiumExtensionIdInvalid => "chromium_extension_id_invalid",
            Self::FirefoxExtensionIdInvalid => "firefox_extension_id_invalid",
            Self::NativeMessageBoundInvalid => "native_message_bound_invalid",
            Self::ProviderValueEmpty => "provider_value_empty",
            Self::FocusDeadlineInvalid => "focus_deadline_invalid",
            Self::WelcomeDeadlineInvalid => "welcome_deadline_invalid",
            Self::SettingsMessageInvalid => "settings_message_invalid",
        }
    }
}

/// A Chromium extension id: 32 letters from `a` to `p`, the first 16 bytes
/// of the SHA-256 of its public key with each hexadecimal digit mapped to a
/// letter (Plan record, browser reading, section 9).
const CHROMIUM_EXTENSION_ID_LENGTH: usize = 32;

/// The time a focus answer needs to cross the native port, the relay and
/// the socket, which the extension's deadline must leave inside the
/// daemon's focus timeout.
pub const RELAY_ALLOWANCE: std::time::Duration = std::time::Duration::from_millis(250);

/// The longest the welcome may be waited for: past a minute, a daemon that
/// has not answered is not going to.
const LONGEST_WELCOME_DEADLINE_MILLISECONDS: u64 = 60_000;

impl BridgeValues {
    /// The values built into this host.
    ///
    /// # Errors
    ///
    /// When the built in file is not valid, which the tests rule out.
    pub fn built_in() -> Result<Self, BridgeValuesError> {
        Self::parse(BRIDGE_VALUES_JSON)
    }

    /// Parses and checks values.
    ///
    /// # Errors
    ///
    /// When the text is not the values, or a value is unusable.
    pub fn parse(text: &str) -> Result<Self, BridgeValuesError> {
        let values: Self =
            serde_json::from_str(text).map_err(|_| BridgeValuesError::Unparseable)?;
        values.check()?;
        Ok(values)
    }

    fn check(&self) -> Result<(), BridgeValuesError> {
        if !is_native_host_name(&self.native_host_name) {
            return Err(BridgeValuesError::NativeHostNameInvalid);
        }
        let chromium_id_valid = self.chromium_extension_id.len() == CHROMIUM_EXTENSION_ID_LENGTH
            && self
                .chromium_extension_id
                .bytes()
                .all(|letter| (b'a'..=b'p').contains(&letter));
        if !chromium_id_valid {
            return Err(BridgeValuesError::ChromiumExtensionIdInvalid);
        }
        let firefox_id_valid = !self.firefox_extension_id.is_empty()
            && !self
                .firefox_extension_id
                .chars()
                .any(|character| character.is_whitespace() || character.is_control());
        if !firefox_id_valid {
            return Err(BridgeValuesError::FirefoxExtensionIdInvalid);
        }
        if self.maximum_native_message_bytes == 0
            || self.maximum_native_message_bytes > BROWSER_NATIVE_MESSAGE_LIMIT_BYTES
        {
            return Err(BridgeValuesError::NativeMessageBoundInvalid);
        }
        let provider_values = [
            &self.provider_id,
            &self.provider_display_name,
            &self.window_kind,
            &self.tab_kind,
        ];
        if provider_values.iter().any(|value| value.is_empty()) {
            return Err(BridgeValuesError::ProviderValueEmpty);
        }
        let focus_deadline =
            std::time::Duration::from_millis(self.focus_answer_deadline_milliseconds);
        if focus_deadline.is_zero()
            || focus_deadline + RELAY_ALLOWANCE > tfii_client::contract_values::FOCUS_TIMEOUT
        {
            return Err(BridgeValuesError::FocusDeadlineInvalid);
        }
        if !(1..=LONGEST_WELCOME_DEADLINE_MILLISECONDS)
            .contains(&self.welcome_deadline_milliseconds)
        {
            return Err(BridgeValuesError::WelcomeDeadlineInvalid);
        }
        if self.settings_message_method.is_empty() || self.settings_message_major_version == 0 {
            return Err(BridgeValuesError::SettingsMessageInvalid);
        }
        Ok(())
    }

    /// The origin Chromium browsers pass as the host's first argument, and
    /// list in the manifest's `allowed_origins`.
    #[must_use]
    pub fn chromium_origin(&self) -> String {
        format!("chrome-extension://{}/", self.chromium_extension_id)
    }
}

/// A host name both families accept: Chromium allows lowercase letters,
/// digits, underscores and dots, and Firefox requires words joined by single
/// dots (Plan record, browser reading, section 1).
fn is_native_host_name(name: &str) -> bool {
    !name.is_empty()
        && name.split('.').all(|word| {
            !word.is_empty()
                && word.bytes().all(|character| {
                    character.is_ascii_lowercase()
                        || character.is_ascii_digit()
                        || character == b'_'
                })
        })
}

#[cfg(test)]
mod tests {
    use tfii_client::contract_values::FOCUS_TIMEOUT;

    use super::{BRIDGE_VALUES_JSON, BridgeValues, BridgeValuesError, RELAY_ALLOWANCE};

    fn built_in_text_with(field: &str, value: &serde_json::Value) -> String {
        let mut values: serde_json::Value =
            serde_json::from_str(BRIDGE_VALUES_JSON).expect("the built in values are JSON");
        values[field] = value.clone();
        values.to_string()
    }

    #[test]
    fn the_built_in_values_parse_and_pass_every_check() {
        let values = BridgeValues::built_in().expect("valid");
        assert_eq!(values.provider_id, "browser-bridge");
        assert_eq!(
            values.chromium_origin(),
            format!("chrome-extension://{}/", values.chromium_extension_id)
        );
    }

    #[test]
    fn the_extension_answers_a_focus_inside_the_daemons_focus_timeout_with_room_for_the_relay() {
        let values = BridgeValues::built_in().expect("valid");
        let deadline = std::time::Duration::from_millis(values.focus_answer_deadline_milliseconds);
        assert!(deadline + RELAY_ALLOWANCE <= FOCUS_TIMEOUT, "{deadline:?}");
    }

    #[test]
    fn a_focus_deadline_reaching_the_daemons_timeout_is_refused() {
        let at_timeout = u64::try_from(FOCUS_TIMEOUT.as_millis()).expect("small");
        for refused in [0, at_timeout - 100, at_timeout, 2500] {
            let text = built_in_text_with(
                "focus_answer_deadline_milliseconds",
                &serde_json::json!(refused),
            );
            assert_eq!(
                BridgeValues::parse(&text),
                Err(BridgeValuesError::FocusDeadlineInvalid),
                "{refused}"
            );
        }
    }

    #[test]
    fn a_welcome_deadline_of_nothing_or_past_a_minute_is_refused() {
        for refused in [0, 60_001] {
            let text =
                built_in_text_with("welcome_deadline_milliseconds", &serde_json::json!(refused));
            assert_eq!(
                BridgeValues::parse(&text),
                Err(BridgeValuesError::WelcomeDeadlineInvalid),
                "{refused}"
            );
        }
    }

    #[test]
    fn an_empty_settings_method_or_a_major_version_of_zero_is_refused() {
        for (field, refused) in [
            ("settings_message_method", serde_json::json!("")),
            ("settings_message_major_version", serde_json::json!(0)),
        ] {
            assert_eq!(
                BridgeValues::parse(&built_in_text_with(field, &refused)),
                Err(BridgeValuesError::SettingsMessageInvalid),
                "{field}"
            );
        }
    }

    #[test]
    fn a_host_name_either_family_would_refuse_is_refused() {
        for refused in [
            "",
            "Upper.case",
            "a..b",
            ".leading",
            "trailing.",
            "has-hyphen",
        ] {
            let text = built_in_text_with("native_host_name", &serde_json::json!(refused));
            assert_eq!(
                BridgeValues::parse(&text),
                Err(BridgeValuesError::NativeHostNameInvalid),
                "{refused}"
            );
        }
    }

    #[test]
    fn a_chromium_id_that_is_not_32_letters_from_a_to_p_is_refused() {
        for refused in ["", "abc", &"q".repeat(32), &"a".repeat(33)] {
            let text = built_in_text_with("chromium_extension_id", &serde_json::json!(refused));
            assert_eq!(
                BridgeValues::parse(&text),
                Err(BridgeValuesError::ChromiumExtensionIdInvalid),
                "{refused}"
            );
        }
    }

    #[test]
    fn a_native_message_bound_past_the_browsers_limit_or_zero_is_refused() {
        for refused in [0, 1024 * 1024 + 1] {
            let text =
                built_in_text_with("maximum_native_message_bytes", &serde_json::json!(refused));
            assert_eq!(
                BridgeValues::parse(&text),
                Err(BridgeValuesError::NativeMessageBoundInvalid)
            );
        }
    }

    #[test]
    fn an_unknown_key_is_refused() {
        let text = built_in_text_with("unexpected", &serde_json::json!(true));
        assert_eq!(
            BridgeValues::parse(&text),
            Err(BridgeValuesError::Unparseable)
        );
    }
}
