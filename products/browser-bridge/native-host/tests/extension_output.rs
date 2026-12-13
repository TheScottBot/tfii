//! The extension's real output, decoded by the Rust codec (WE8, test-T8
//! finding 1). `extension/tests/fixtures/extension-session.ndjson` is what
//! the extension posts for a browser whose titles and URLs hold everything
//! a page can put there: lone surrogates, control characters, characters
//! outside the basic plane and text past every bound. The extension's own
//! test checks the file is exactly what it posts, so a message the codec
//! would refuse cannot pass either side unseen.

use tfii_protocol::codec::decode_line;

const EXTENSION_SESSION: &str =
    include_str!("../../extension/tests/fixtures/extension-session.ndjson");

#[test]
fn every_message_the_extension_posts_decodes_with_the_rust_codec() {
    let lines: Vec<&str> = EXTENSION_SESSION.lines().collect();
    assert!(lines.len() >= 4, "{} lines", lines.len());
    for (index, line) in lines.iter().enumerate() {
        assert!(
            decode_line(line.as_bytes()).is_ok(),
            "line {} does not decode: {line}",
            index + 1
        );
    }
}

#[test]
fn the_session_holds_a_hello_a_snapshot_and_changes() {
    for method in ["\"hello\"", "\"provider.snapshot\"", "\"provider.changes\""] {
        assert!(EXTENSION_SESSION.contains(method), "{method}");
    }
}
