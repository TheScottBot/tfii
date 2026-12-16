//! Why a configuration file was refused. A reason names the field and the
//! rule broken, and a host rule by its position, never a value from the
//! file: a host rule may say which bank the user uses (section 22), and the
//! log records categories only (section 21).

use std::fmt;

/// Why the file was refused. The last good configuration stays in force.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfigurationProblem {
    /// The file exists but could not be read, or is not a regular file.
    Unreadable,
    /// The file is larger than [`crate::MAXIMUM_FILE_BYTES`].
    TooLarge,
    /// The file starts with a byte order mark.
    ByteOrderMark,
    /// The file is not UTF-8.
    NotUtf8,
    /// The file is not JSON; the line and column are where reading stopped.
    NotJson { line: usize, column: usize },
    /// A name appears twice in one object.
    DuplicateName { line: usize, column: usize },
    /// The file, or `browser`, is not an object.
    NotAnObject { field: &'static str },
    /// The file has no `format_version`.
    VersionMissing,
    /// `format_version` is not `1`.
    VersionUnsupported,
    /// An object holds a name the format does not have. The name itself is
    /// not given, since it is the file's text.
    UnknownName { within: &'static str },
    /// A field holds a value of the wrong type.
    WrongType {
        field: &'static str,
        expected: &'static str,
    },
    /// `browser.excluded_url_hosts` holds more than
    /// [`crate::MAXIMUM_EXCLUDED_URL_HOSTS`] rules.
    TooManyHostRules,
    /// One host rule is refused; `position` counts from 1.
    HostRule {
        position: usize,
        problem: HostRuleProblem,
    },
}

/// Why one host rule is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HostRuleProblem {
    /// The rule is not a string.
    NotText,
    /// The rule is empty.
    Empty,
    /// The rule is longer than [`crate::MAXIMUM_HOST_RULE_SCALARS`].
    TooLong,
    /// The rule starts or ends with a dot, or holds two in a row.
    EmptyLabel,
    /// The rule holds a character no host name holds: a space, a control
    /// or invisible character, ASCII punctuation other than `-` and `_`, or
    /// a compatibility form the URL parser maps to punctuation or a dot.
    ForbiddenCharacter,
    /// The last label is a number, decimal or `0x` hexadecimal, so the URL
    /// parser reads the rule as an IPv4 address.
    NumericLastLabel,
    /// A label starts with a combining mark.
    MarkStartsLabel,
}

const EXCLUDED_URL_HOSTS: &str = "browser.excluded_url_hosts";

impl ConfigurationProblem {
    /// The category logged for it.
    #[must_use]
    pub fn category(self) -> &'static str {
        match self {
            Self::Unreadable => "unreadable",
            Self::TooLarge => "too_large",
            Self::ByteOrderMark => "byte_order_mark",
            Self::NotUtf8 => "not_utf8",
            Self::NotJson { .. } => "not_json",
            Self::DuplicateName { .. } => "duplicate_name",
            Self::NotAnObject { .. } => "not_an_object",
            Self::VersionMissing => "version_missing",
            Self::VersionUnsupported => "version_unsupported",
            Self::UnknownName { .. } => "unknown_name",
            Self::WrongType { .. } => "wrong_type",
            Self::TooManyHostRules => "too_many_host_rules",
            Self::HostRule { problem, .. } => problem.category(),
        }
    }

    /// The field the problem is in, as the format names it, when there is
    /// one.
    #[must_use]
    pub fn field(self) -> Option<&'static str> {
        match self {
            Self::NotAnObject { field } | Self::WrongType { field, .. } => Some(field),
            Self::UnknownName { within } => Some(within),
            Self::VersionMissing | Self::VersionUnsupported => Some("format_version"),
            Self::TooManyHostRules | Self::HostRule { .. } => Some(EXCLUDED_URL_HOSTS),
            _ => None,
        }
    }

    /// The position of the host rule refused, counting from 1.
    #[must_use]
    pub fn position(self) -> Option<usize> {
        match self {
            Self::HostRule { position, .. } => Some(position),
            _ => None,
        }
    }
}

impl HostRuleProblem {
    /// The category logged for it.
    #[must_use]
    pub fn category(self) -> &'static str {
        match self {
            Self::NotText => "host_rule_not_text",
            Self::Empty => "host_rule_empty",
            Self::TooLong => "host_rule_too_long",
            Self::EmptyLabel => "host_rule_empty_label",
            Self::ForbiddenCharacter => "host_rule_forbidden_character",
            Self::NumericLastLabel => "host_rule_numeric_last_label",
            Self::MarkStartsLabel => "host_rule_mark_starts_label",
        }
    }

    fn description(self) -> &'static str {
        match self {
            Self::NotText => "is not text",
            Self::Empty => "is empty",
            Self::TooLong => "is longer than a host name may be",
            Self::EmptyLabel => "starts or ends with a dot, or holds two dots in a row",
            Self::ForbiddenCharacter => "holds a character no host name holds",
            Self::NumericLastLabel => "ends in a number, which reads as an address",
            Self::MarkStartsLabel => "has a label starting with a combining mark",
        }
    }
}

impl fmt::Display for ConfigurationProblem {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            Self::Unreadable => formatter.write_str("the file could not be read as a regular file"),
            Self::TooLarge => write!(
                formatter,
                "the file is larger than {} bytes",
                crate::MAXIMUM_FILE_BYTES
            ),
            Self::ByteOrderMark => formatter.write_str("the file starts with a byte order mark"),
            Self::NotUtf8 => formatter.write_str("the file is not UTF-8"),
            Self::NotJson { line, column } => {
                write!(
                    formatter,
                    "the file is not JSON, at line {line}, column {column}"
                )
            }
            Self::DuplicateName { line, column } => write!(
                formatter,
                "a name appears twice in one object, at line {line}, column {column}"
            ),
            Self::NotAnObject { field } => write!(formatter, "{field} is not an object"),
            Self::VersionMissing => formatter.write_str("format_version is missing"),
            Self::VersionUnsupported => formatter.write_str("format_version is not 1"),
            Self::UnknownName { within } => {
                write!(formatter, "{within} holds a name the format does not have")
            }
            Self::WrongType { field, expected } => {
                write!(formatter, "{field} is not {expected}")
            }
            Self::TooManyHostRules => write!(
                formatter,
                "{EXCLUDED_URL_HOSTS} holds more than {} rules",
                crate::MAXIMUM_EXCLUDED_URL_HOSTS
            ),
            Self::HostRule { position, problem } => write!(
                formatter,
                "{EXCLUDED_URL_HOSTS}: rule {position} {}",
                problem.description()
            ),
        }
    }
}

impl std::error::Error for ConfigurationProblem {}
