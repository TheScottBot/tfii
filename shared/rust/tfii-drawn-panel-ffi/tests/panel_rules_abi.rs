//! The lending and displayable text ABI, as the Windows panel's C# calls it,
//! and its header kept equal to the library.
// Calling the ABI is calling `unsafe extern "C"` functions; this crate is on
// the unsafe allowlist (section 3).
#![allow(unsafe_code)]

use std::cell::RefCell;
use std::path::PathBuf;

use serde_json::{Value, json};
use tfii_drawn_panel_ffi::{
    TFII_DISPLAYABLE_TEXT_DESTINATION_TOO_SMALL, TFII_DISPLAYABLE_TEXT_INTERNAL_FAILURE,
    TFII_DISPLAYABLE_TEXT_INVALID_ARGUMENT, TFII_DISPLAYABLE_TEXT_OK,
    TFII_LENDING_INTERNAL_FAILURE, TFII_LENDING_INVALID_ARGUMENT, TFII_LENDING_LENT,
    TFII_LENDING_MAXIMUM_PROVIDERS_BYTES, TFII_LENDING_NO_LENDER, TFII_LENDING_NO_PROCESS_KNOWN,
    TFII_LENDING_REFUSED, displayable_bytes, lend_with, tfii_displayable_text,
    tfii_lend_foreground, with_output_zeroed_first,
};
use tfii_foreground_lending::{ForegroundLender, LendingRefused};

/// A lender that records every process it is asked to lend to, and refuses
/// when told to, as Windows does when the caller is not in front.
struct RecordingLender {
    refuses: bool,
    asked: RefCell<Vec<u32>>,
}

impl RecordingLender {
    fn new(refuses: bool) -> Self {
        Self {
            refuses,
            asked: RefCell::new(Vec::new()),
        }
    }
}

impl ForegroundLender for RecordingLender {
    fn allow_set_foreground_window(&self, process_id: u32) -> Result<(), LendingRefused> {
        self.asked.borrow_mut().push(process_id);
        if self.refuses {
            Err(LendingRefused)
        } else {
            Ok(())
        }
    }
}

fn session(process_id: Option<u64>) -> Value {
    let mut session = json!({"instance_label": "main", "status": {"state": "healthy"}});
    if let Some(process_id) = process_id {
        session["process_id"] = json!(process_id);
    }
    session
}

fn listing(sessions: &[Value]) -> Vec<u8> {
    serde_json::to_vec(&json!([
        {"provider_id": "browser-bridge", "display_name": "Browsers", "sessions": [session(Some(77))]},
        {"provider_id": "win32-windows", "display_name": "Windows", "sessions": sessions},
    ]))
    .expect("JSON")
}

fn lend(lender: &RecordingLender, provider: &str, providers: &[u8]) -> (i32, u32) {
    lend_with(
        Some(lender as &dyn ForegroundLender),
        Some(provider.as_bytes()),
        Some(providers),
    )
}

#[test]
fn the_one_live_session_of_the_things_own_provider_is_lent_to() {
    let lender = RecordingLender::new(false);
    let outcome = lend(&lender, "win32-windows", &listing(&[session(Some(4242))]));
    assert_eq!(outcome, (TFII_LENDING_LENT, 4242));
    assert_eq!(*lender.asked.borrow(), vec![4242]);
}

#[test]
fn a_refused_lending_names_the_process_it_was_refused_for() {
    let lender = RecordingLender::new(true);
    let outcome = lend(&lender, "win32-windows", &listing(&[session(Some(4242))]));
    assert_eq!(outcome, (TFII_LENDING_REFUSED, 4242));
}

#[test]
fn no_process_is_lent_to_without_exactly_one_session_carrying_an_ordinary_id() {
    for sessions in [
        vec![],
        vec![session(None)],
        vec![session(Some(0))],
        vec![session(Some(u64::from(u32::MAX)))],
        vec![session(Some(10)), session(Some(11))],
    ] {
        let lender = RecordingLender::new(false);
        let outcome = lend(&lender, "win32-windows", &listing(&sessions));
        assert_eq!(outcome, (TFII_LENDING_NO_PROCESS_KNOWN, 0), "{sessions:?}");
        assert!(lender.asked.borrow().is_empty(), "{sessions:?}");
    }
    let lender = RecordingLender::new(false);
    let unlisted = lend(
        &lender,
        "provider-not-listed",
        &listing(&[session(Some(5))]),
    );
    assert_eq!(unlisted, (TFII_LENDING_NO_PROCESS_KNOWN, 0));
}

#[test]
fn without_a_lender_nothing_is_lent_once_the_arguments_are_valid() {
    let outcome = lend_with(
        None,
        Some(b"win32-windows"),
        Some(&listing(&[session(Some(9))])),
    );
    assert_eq!(outcome, (TFII_LENDING_NO_LENDER, 0));
    let refused_first = lend_with(None, Some(b""), Some(&listing(&[])));
    assert_eq!(refused_first, (TFII_LENDING_INVALID_ARGUMENT, 0));
}

#[test]
fn a_provider_id_or_listing_the_protocol_refuses_lends_nothing() {
    let lender = RecordingLender::new(false);
    let valid = listing(&[session(Some(9))]);
    let unknown_field = serde_json::to_vec(&json!([
        {"provider_id": "win32-windows", "display_name": "Windows", "sessions": [session(Some(9))], "extra": 1},
    ]))
    .expect("JSON");
    let over_bound = vec![b' '; TFII_LENDING_MAXIMUM_PROVIDERS_BYTES + 1];
    for (provider, providers) in [
        (&b""[..], &valid[..]),
        (&b"\xff\xfe"[..], &valid[..]),
        (&b"win32-windows"[..], &b"{\"not\":\"a list\"}"[..]),
        (&b"win32-windows"[..], &unknown_field[..]),
        (&b"win32-windows"[..], &over_bound[..]),
    ] {
        let outcome = lend_with(
            Some(&lender as &dyn ForegroundLender),
            Some(provider),
            Some(providers),
        );
        assert_eq!(outcome, (TFII_LENDING_INVALID_ARGUMENT, 0));
    }
    assert!(lender.asked.borrow().is_empty());
}

#[test]
fn the_exported_function_refuses_a_null_pointer_with_a_length_and_writes_zero() {
    let providers = listing(&[session(Some(9))]);
    let mut lent_process_id = 123_u32;
    // SAFETY: every pointer is null or valid for its length.
    let status = unsafe {
        tfii_lend_foreground(
            std::ptr::null(),
            4,
            providers.as_ptr(),
            providers.len(),
            &raw mut lent_process_id,
        )
    };
    assert_eq!(status, TFII_LENDING_INVALID_ARGUMENT);
    assert_eq!(lent_process_id, 0);
}

#[test]
fn a_caught_fault_leaves_zero_in_the_output_and_reports_internal_failure() {
    let mut lent_process_id: u32 = 7;
    // SAFETY: the output is a live local, used by nothing else.
    let status = unsafe {
        with_output_zeroed_first(
            &raw mut lent_process_id,
            TFII_LENDING_INTERNAL_FAILURE,
            || panic!("a fault inside the library"),
        )
    };
    assert_eq!(status, TFII_LENDING_INTERNAL_FAILURE);
    assert_eq!(lent_process_id, 0);

    let mut written_length: usize = 7;
    // SAFETY: as above.
    let status = unsafe {
        with_output_zeroed_first(
            &raw mut written_length,
            TFII_DISPLAYABLE_TEXT_INTERNAL_FAILURE,
            || panic!("a fault inside the library"),
        )
    };
    assert_eq!(status, TFII_DISPLAYABLE_TEXT_INTERNAL_FAILURE);
    assert_eq!(written_length, 0);

    // Without a fault the body's value is reported, and a null output is
    // left alone.
    let mut reported: u32 = 0;
    // SAFETY: as above.
    let status = unsafe { with_output_zeroed_first(&raw mut reported, 9, || (0, 5)) };
    assert_eq!((status, reported), (0, 5));
    // SAFETY: a null output is never written.
    let status = unsafe { with_output_zeroed_first(std::ptr::null_mut::<u32>(), 9, || (0, 5)) };
    assert_eq!(status, 0);
}

#[cfg(not(windows))]
#[test]
fn the_exported_function_has_no_lender_away_from_windows() {
    let provider = b"win32-windows";
    let providers = listing(&[session(Some(9))]);
    let mut lent_process_id = 123_u32;
    // SAFETY: every pointer is valid for its length.
    let status = unsafe {
        tfii_lend_foreground(
            provider.as_ptr(),
            provider.len(),
            providers.as_ptr(),
            providers.len(),
            &raw mut lent_process_id,
        )
    };
    assert_eq!(status, TFII_LENDING_NO_LENDER);
    assert_eq!(lent_process_id, 0);
}

/// On Windows the system itself lends: a test process that does not hold
/// the foreground is refused, and one that does is lent to. Either way the
/// process is named, which is all this can rely on.
#[cfg(windows)]
#[test]
fn the_exported_function_lends_through_windows_itself() {
    let provider = b"win32-windows";
    let process_id = std::process::id();
    let providers = listing(&[session(Some(u64::from(process_id)))]);
    let mut lent_process_id = 0_u32;
    // SAFETY: every pointer is valid for its length.
    let status = unsafe {
        tfii_lend_foreground(
            provider.as_ptr(),
            provider.len(),
            providers.as_ptr(),
            providers.len(),
            &raw mut lent_process_id,
        )
    };
    assert!(
        status == TFII_LENDING_LENT || status == TFII_LENDING_REFUSED,
        "{status}"
    );
    assert_eq!(lent_process_id, process_id);
}

/// Calls the exported displayable text function with a destination of
/// `capacity` bytes, giving the status and the text written.
fn displayable_through_abi(text: &[u8], capacity: usize) -> (i32, String) {
    let mut destination = vec![0_u8; capacity];
    let mut written_length = usize::MAX;
    // SAFETY: both buffers are valid for their lengths and do not overlap.
    let status = unsafe {
        tfii_displayable_text(
            text.as_ptr(),
            text.len(),
            destination.as_mut_ptr(),
            destination.len(),
            &raw mut written_length,
        )
    };
    destination.truncate(written_length);
    (
        status,
        String::from_utf8(destination).expect("the rule writes UTF-8"),
    )
}

#[test]
fn provider_text_is_shown_by_the_shared_rule() {
    let text = "Plan\u{200b}\u{202e}ning\u{1b}[2J";
    let expected = tfii_displayable_text::displayable(text);
    assert_eq!(expected, "Planning[2J");
    assert_eq!(
        displayable_through_abi(text.as_bytes(), text.len()),
        (TFII_DISPLAYABLE_TEXT_OK, expected)
    );
}

#[test]
fn a_destination_too_short_for_the_shown_text_is_refused_and_left_alone() {
    let (status, written) = displayable_through_abi(b"visible", 6);
    assert_eq!(status, TFII_DISPLAYABLE_TEXT_DESTINATION_TOO_SMALL);
    assert_eq!(written, "");
    // Text that shows nothing needs no destination at all.
    let mut written_length = 9_usize;
    // SAFETY: the text is valid for its length; the destination is null with
    // no capacity.
    let status = unsafe {
        tfii_displayable_text(
            "\u{200b}".as_ptr(),
            3,
            std::ptr::null_mut(),
            0,
            &raw mut written_length,
        )
    };
    assert_eq!((status, written_length), (TFII_DISPLAYABLE_TEXT_OK, 0));
}

#[test]
fn text_that_is_not_utf8_or_a_null_pointer_with_a_length_is_refused() {
    assert_eq!(
        displayable_bytes(Some(b"\xc3\x28")),
        Err(TFII_DISPLAYABLE_TEXT_INVALID_ARGUMENT)
    );
    assert_eq!(
        displayable_bytes(None),
        Err(TFII_DISPLAYABLE_TEXT_INVALID_ARGUMENT)
    );
    let mut written_length = 9_usize;
    let mut destination = [0_u8; 4];
    // SAFETY: the text pointer is null, which is refused for any length;
    // the destination is valid for its length.
    let status = unsafe {
        tfii_displayable_text(
            std::ptr::null(),
            2,
            destination.as_mut_ptr(),
            destination.len(),
            &raw mut written_length,
        )
    };
    assert_eq!(
        (status, written_length),
        (TFII_DISPLAYABLE_TEXT_INVALID_ARGUMENT, 0)
    );
}

// The header agrees with the library.

fn crate_text(relative_path: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(relative_path);
    std::fs::read_to_string(&path)
        .unwrap_or_else(|read_error| panic!("reading {}: {read_error}", path.display()))
}

/// Each `pub const NAME: TYPE = VALUE;` of the library's panel rules, as
/// the header must define it, with digit separators gone.
fn library_constants() -> Vec<(String, String)> {
    crate_text("src/panel_rules.rs")
        .lines()
        .filter_map(|line| line.strip_prefix("pub const "))
        .map(|constant| {
            let (name, rest) = constant.split_once(':').expect("a typed constant");
            let value = rest
                .split_once('=')
                .expect("a value")
                .1
                .trim()
                .trim_end_matches(';')
                .replace('_', "");
            (name.trim().to_owned(), value)
        })
        .collect()
}

#[test]
fn the_header_defines_every_constant_with_the_librarys_value_and_no_other() {
    let header = crate_text("include/tfii_panel_rules.h");
    let defined: Vec<(String, String)> = header
        .lines()
        .filter_map(|line| line.strip_prefix("#define TFII_"))
        .filter(|definition| !definition.starts_with("PANEL_RULES_H"))
        .map(|definition| {
            let (name, value) = definition.split_once(' ').expect("a value");
            (
                format!("TFII_{name}"),
                value.trim_end_matches('u').to_owned(),
            )
        })
        .collect();
    let mut expected = library_constants();
    expected.sort();
    let mut found = defined;
    found.sort();
    assert_eq!(found, expected);
}

#[test]
fn the_header_declares_every_exported_function_with_the_librarys_parameters() {
    let header: String = crate_text("include/tfii_panel_rules.h")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let source = crate_text("src/panel_rules.rs");
    let c_types = [
        ("*const u8", "const uint8_t *"),
        ("*mut u8", "uint8_t *"),
        ("*mut u32", "uint32_t *"),
        ("*mut usize", "size_t *"),
        ("usize", "size_t "),
        ("i32", "int32_t "),
    ];
    let mut exported = 0;
    for (start, _) in source.match_indices("extern \"C\" fn ") {
        exported += 1;
        let signature = &source[start + "extern \"C\" fn ".len()..];
        let signature = &signature[..signature.find('{').expect("a body")];
        let (name, rest) = signature.split_once('(').expect("parameters");
        let (parameters, returned) = rest.rsplit_once(')').expect("closed");
        let c_parameter = |parameter: &str| {
            let (parameter_name, rust_type) = parameter.split_once(':').expect("typed");
            let c_type = c_types
                .iter()
                .find(|(rust, _)| *rust == rust_type.trim())
                .map(|(_, c_type)| *c_type)
                .expect("a C type for every Rust type");
            format!("{c_type}{}", parameter_name.trim())
        };
        let parameters: Vec<String> = parameters
            .split(',')
            .map(str::trim)
            .filter(|parameter| !parameter.is_empty())
            .map(c_parameter)
            .collect();
        assert_eq!(returned.trim(), "-> i32");
        let declaration = format!("int32_t {}({});", name.trim(), parameters.join(", "));
        assert!(
            header.contains(&declaration),
            "the header lacks {declaration}"
        );
    }
    assert_eq!(exported, 2);
    assert_eq!(header.matches(");").count(), exported);
}
