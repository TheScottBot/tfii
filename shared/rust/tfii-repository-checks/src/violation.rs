//! One reported breach of a repository rule.

use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Violation {
    /// Path relative to the repository root, with forward slashes.
    pub path: String,
    /// One based; zero when the breach belongs to the whole file.
    pub line_number: usize,
    pub rule: &'static str,
    pub detail: String,
}

impl fmt::Display for Violation {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "{}:{}: {}: {}",
            self.path, self.line_number, self.rule, self.detail
        )
    }
}
