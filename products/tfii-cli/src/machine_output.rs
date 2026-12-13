//! The machine output: each value is one of the schema's generated types,
//! written as one line of compact JSON (section 12). Its shape is the
//! protocol's own, so it is exactly as stable as the protocol, and a script
//! can read it with any JSON reader. Provider text is kept exactly, never
//! stripped, but no terminal hazard is ever written raw: JSON escapes C0
//! itself, and DEL, C1 and the disguising characters of
//! [`crate::terminal_text`], which JSON may leave raw, are escaped here too,
//! so the machine output is as safe to show on a terminal as the human one.

use std::fmt::Write;

use serde::Serialize;

use crate::terminal_text::is_terminal_hazard;

/// `value` as one line of JSON, without its line break.
///
/// # Errors
///
/// Never for the generated types, which hold only strings, integers,
/// booleans and lists; reported rather than assumed all the same.
pub fn json_line<Shown: Serialize>(value: &Shown) -> std::io::Result<String> {
    let compact = serde_json::to_string(value).map_err(std::io::Error::other)?;
    // Outside its strings, compact JSON holds only printable ASCII, so any
    // hazard left is inside a string, where its escape stands for the same
    // character. Every hazard lies in the Basic Multilingual Plane, so one
    // four digit escape writes it.
    let mut escaped = String::with_capacity(compact.len());
    for character in compact.chars() {
        if is_terminal_hazard(character) {
            write!(escaped, "\\u{:04x}", u32::from(character)).map_err(std::io::Error::other)?;
        } else {
            escaped.push(character);
        }
    }
    Ok(escaped)
}

#[cfg(test)]
mod tests {
    use super::json_line;
    use crate::terminal_text::is_terminal_hazard;

    #[test]
    fn delete_c1_and_disguising_characters_are_escaped_and_read_back_as_the_same_string() {
        let text = "a\u{7f}b\u{9b}c\u{1b}d\u{85}e\u{202e}f";
        let line = json_line(&text).expect("a string serialises");
        assert!(!line.chars().any(is_terminal_hazard), "{line:?}");
        assert_eq!(line, r#""a\u007fb\u009bc\u001bd\u0085e\u202ef""#);
        let read_back: String = serde_json::from_str(&line).expect("valid JSON");
        assert_eq!(read_back, text);
    }
}
