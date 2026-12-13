//! The tray icon's C ABI, called from Rust as the panel apps call it: every
//! refusal returns its own status and leaves the caller's buffer untouched,
//! and the header the apps compile against agrees with the library.
// Calling the ABI is calling `unsafe extern "C"` functions; this crate is on
// the unsafe allowlist (section 3).
#![allow(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::ptr;

use tfii_drawn_panel_ffi::{
    TFII_TRAY_ICON_BYTES_PER_PIXEL, TFII_TRAY_ICON_MAXIMUM_PIXELS, TFII_TRAY_ICON_MINIMUM_PIXELS,
    TFII_TRAY_ICON_STATE_ACTIVE, TFII_TRAY_ICON_STATE_MUTED,
    TFII_TRAY_ICON_STATUS_COLOUR_OUT_OF_RANGE, TFII_TRAY_ICON_STATUS_DESTINATION_LENGTH_MISMATCH,
    TFII_TRAY_ICON_STATUS_INTERNAL_FAILURE, TFII_TRAY_ICON_STATUS_NULL_DESTINATION,
    TFII_TRAY_ICON_STATUS_OK, TFII_TRAY_ICON_STATUS_SIZE_OUT_OF_RANGE,
    TFII_TRAY_ICON_STATUS_UNKNOWN_STATE, tfii_tray_icon_buffer_length, tfii_tray_icon_render,
    tfii_tray_icon_render_template_mask,
};
use tfii_tray_icon::{
    ThemeColour, TrayIconColours, TrayIconSize, TrayIconState, render_template_mask,
    render_tray_icon,
};

/// Thyme's three tray icon tokens, packed as the panel apps pass them. The
/// golden images in `tfii-tray-icon` check the colours themselves; here they
/// only need to be valid.
const PANEL_FILL: u32 = 0x0012_131c;
const OUTLINE_COLOUR: u32 = 0x00f5_9ef3;
const PRIMARY_TEXT: u32 = 0x00f8_94f8;

/// What the caller's buffer starts as, so a test can see it was not written.
const UNTOUCHED: u8 = 0xa5;

fn expected_colours() -> TrayIconColours {
    let unpack = |packed| ThemeColour::from_packed_rgb(packed).expect("24 bits");
    TrayIconColours {
        panel_fill: unpack(PANEL_FILL),
        outline_colour: unpack(OUTLINE_COLOUR),
        primary_text: unpack(PRIMARY_TEXT),
    }
}

fn render_icon(size_pixels: u32, state: u32, destination: &mut [u8]) -> i32 {
    // SAFETY: the pointer and length describe `destination`, a live, unaliased
    // slice for the whole call.
    unsafe {
        tfii_tray_icon_render(
            size_pixels,
            PANEL_FILL,
            OUTLINE_COLOUR,
            PRIMARY_TEXT,
            state,
            destination.as_mut_ptr(),
            destination.len(),
        )
    }
}

fn render_mask(size_pixels: u32, state: u32, destination: &mut [u8]) -> i32 {
    // SAFETY: as in `render_icon`.
    unsafe {
        tfii_tray_icon_render_template_mask(
            size_pixels,
            state,
            destination.as_mut_ptr(),
            destination.len(),
        )
    }
}

#[test]
fn the_buffer_length_is_four_bytes_a_pixel_and_zero_outside_the_bounds() {
    assert_eq!(tfii_tray_icon_buffer_length(8), 8 * 8 * 4);
    assert_eq!(tfii_tray_icon_buffer_length(22), 22 * 22 * 4);
    assert_eq!(tfii_tray_icon_buffer_length(256), 256 * 256 * 4);
    for requested_pixels in [0, 7, 257, u32::MAX] {
        assert_eq!(tfii_tray_icon_buffer_length(requested_pixels), 0);
    }
}

#[test]
fn a_buffer_of_the_right_length_receives_the_same_icon_as_the_rust_api() {
    let size = TrayIconSize::new(22).expect("in range");
    for (abi_state, state) in [
        (TFII_TRAY_ICON_STATE_ACTIVE, TrayIconState::Active),
        (TFII_TRAY_ICON_STATE_MUTED, TrayIconState::Muted),
    ] {
        let mut icon = vec![UNTOUCHED; tfii_tray_icon_buffer_length(22)];
        assert_eq!(
            render_icon(22, abi_state, &mut icon),
            TFII_TRAY_ICON_STATUS_OK
        );
        assert_eq!(
            icon,
            render_tray_icon(size, &expected_colours(), state).pixels()
        );

        let mut mask = vec![UNTOUCHED; tfii_tray_icon_buffer_length(22)];
        assert_eq!(
            render_mask(22, abi_state, &mut mask),
            TFII_TRAY_ICON_STATUS_OK
        );
        assert_eq!(mask, render_template_mask(size, state).pixels());
    }
}

#[test]
fn a_buffer_of_the_wrong_length_is_refused_and_left_untouched() {
    let expected_length = tfii_tray_icon_buffer_length(16);
    for wrong_length in [
        1,
        expected_length - 1,
        expected_length + 1,
        expected_length * 2,
    ] {
        let mut destination = vec![UNTOUCHED; wrong_length];
        assert_eq!(
            render_icon(16, TFII_TRAY_ICON_STATE_ACTIVE, &mut destination),
            TFII_TRAY_ICON_STATUS_DESTINATION_LENGTH_MISMATCH
        );
        assert_eq!(
            render_mask(16, TFII_TRAY_ICON_STATE_ACTIVE, &mut destination),
            TFII_TRAY_ICON_STATUS_DESTINATION_LENGTH_MISMATCH
        );
        assert!(destination.iter().all(|byte| *byte == UNTOUCHED));
    }
}

#[test]
fn a_null_destination_is_refused_whatever_length_it_claims() {
    for claimed_length in [0, tfii_tray_icon_buffer_length(16)] {
        // SAFETY: a null destination is the case under test; the function
        // must refuse it without writing.
        let icon_status = unsafe {
            tfii_tray_icon_render(
                16,
                PANEL_FILL,
                OUTLINE_COLOUR,
                PRIMARY_TEXT,
                TFII_TRAY_ICON_STATE_ACTIVE,
                ptr::null_mut(),
                claimed_length,
            )
        };
        assert_eq!(icon_status, TFII_TRAY_ICON_STATUS_NULL_DESTINATION);
        // SAFETY: as above.
        let mask_status = unsafe {
            tfii_tray_icon_render_template_mask(
                16,
                TFII_TRAY_ICON_STATE_MUTED,
                ptr::null_mut(),
                claimed_length,
            )
        };
        assert_eq!(mask_status, TFII_TRAY_ICON_STATUS_NULL_DESTINATION);
    }
}

/// A length no slice can have is refused before anything else is read from
/// it, whatever the size, so no slice is ever formed from it.
#[test]
fn a_length_above_the_largest_slice_is_refused_as_a_length_mismatch_whatever_the_size() {
    let mut byte = UNTOUCHED;
    let too_long = usize::try_from(isize::MAX).expect("fits") + 1;
    for claimed_length in [too_long, usize::MAX] {
        for size_pixels in [7, 16] {
            // SAFETY: the claimed length is the case under test and must be
            // refused before the pointer is used; the pointer is to one live
            // byte.
            let icon_status = unsafe {
                tfii_tray_icon_render(
                    size_pixels,
                    PANEL_FILL,
                    OUTLINE_COLOUR,
                    PRIMARY_TEXT,
                    TFII_TRAY_ICON_STATE_ACTIVE,
                    &raw mut byte,
                    claimed_length,
                )
            };
            assert_eq!(
                icon_status,
                TFII_TRAY_ICON_STATUS_DESTINATION_LENGTH_MISMATCH
            );
            // SAFETY: as above.
            let mask_status = unsafe {
                tfii_tray_icon_render_template_mask(
                    size_pixels,
                    TFII_TRAY_ICON_STATE_ACTIVE,
                    &raw mut byte,
                    claimed_length,
                )
            };
            assert_eq!(
                mask_status,
                TFII_TRAY_ICON_STATUS_DESTINATION_LENGTH_MISMATCH
            );
        }
    }
    assert_eq!(byte, UNTOUCHED);
}

#[test]
fn a_size_outside_the_bounds_is_refused() {
    let mut destination = vec![UNTOUCHED; tfii_tray_icon_buffer_length(8)];
    for requested_pixels in [0, 7, 257, u32::MAX] {
        assert_eq!(
            render_icon(
                requested_pixels,
                TFII_TRAY_ICON_STATE_ACTIVE,
                &mut destination
            ),
            TFII_TRAY_ICON_STATUS_SIZE_OUT_OF_RANGE
        );
        assert_eq!(
            render_mask(
                requested_pixels,
                TFII_TRAY_ICON_STATE_ACTIVE,
                &mut destination
            ),
            TFII_TRAY_ICON_STATUS_SIZE_OUT_OF_RANGE
        );
    }
    assert!(destination.iter().all(|byte| *byte == UNTOUCHED));
}

#[test]
fn an_unknown_state_is_refused() {
    let mut destination = vec![UNTOUCHED; tfii_tray_icon_buffer_length(16)];
    for unknown_state in [2, u32::MAX] {
        assert_eq!(
            render_icon(16, unknown_state, &mut destination),
            TFII_TRAY_ICON_STATUS_UNKNOWN_STATE
        );
        assert_eq!(
            render_mask(16, unknown_state, &mut destination),
            TFII_TRAY_ICON_STATUS_UNKNOWN_STATE
        );
    }
    assert!(destination.iter().all(|byte| *byte == UNTOUCHED));
}

#[test]
fn a_colour_with_bits_above_twenty_four_is_refused() {
    let mut destination = vec![UNTOUCHED; tfii_tray_icon_buffer_length(16)];
    let out_of_range = 0x0100_0000;
    for colours in [
        [out_of_range, OUTLINE_COLOUR, PRIMARY_TEXT],
        [PANEL_FILL, out_of_range, PRIMARY_TEXT],
        [PANEL_FILL, OUTLINE_COLOUR, out_of_range],
    ] {
        // SAFETY: as in `render_icon`.
        let status = unsafe {
            tfii_tray_icon_render(
                16,
                colours[0],
                colours[1],
                colours[2],
                TFII_TRAY_ICON_STATE_ACTIVE,
                destination.as_mut_ptr(),
                destination.len(),
            )
        };
        assert_eq!(status, TFII_TRAY_ICON_STATUS_COLOUR_OUT_OF_RANGE);
    }
    assert!(destination.iter().all(|byte| *byte == UNTOUCHED));
}

#[test]
fn every_status_is_distinct_and_success_is_zero() {
    let statuses = [
        TFII_TRAY_ICON_STATUS_OK,
        TFII_TRAY_ICON_STATUS_NULL_DESTINATION,
        TFII_TRAY_ICON_STATUS_SIZE_OUT_OF_RANGE,
        TFII_TRAY_ICON_STATUS_DESTINATION_LENGTH_MISMATCH,
        TFII_TRAY_ICON_STATUS_COLOUR_OUT_OF_RANGE,
        TFII_TRAY_ICON_STATUS_UNKNOWN_STATE,
    ];
    assert_eq!(TFII_TRAY_ICON_STATUS_OK, 0);
    let mut sorted = statuses.to_vec();
    sorted.sort_unstable();
    sorted.dedup();
    assert_eq!(sorted.len(), statuses.len());
    assert_ne!(TFII_TRAY_ICON_STATE_ACTIVE, TFII_TRAY_ICON_STATE_MUTED);
}

#[test]
fn the_bounds_match_the_renderer() {
    assert_eq!(
        TFII_TRAY_ICON_MINIMUM_PIXELS,
        tfii_tray_icon::MINIMUM_TRAY_ICON_PIXELS
    );
    assert_eq!(
        TFII_TRAY_ICON_MAXIMUM_PIXELS,
        tfii_tray_icon::MAXIMUM_TRAY_ICON_PIXELS
    );
    assert_eq!(
        usize::try_from(TFII_TRAY_ICON_BYTES_PER_PIXEL).expect("fits"),
        tfii_tray_icon::BYTES_PER_PIXEL
    );
}

fn header_text() -> String {
    let header_path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("include/tfii_drawn_panel_ffi.h");
    std::fs::read_to_string(&header_path)
        .unwrap_or_else(|read_error| panic!("reading {}: {read_error}", header_path.display()))
}

/// Every `#define NAME VALUE` in the header, with an unsigned suffix removed.
fn header_definitions() -> BTreeMap<String, i64> {
    header_text()
        .lines()
        .filter_map(|line| line.strip_prefix("#define "))
        .filter_map(|definition| {
            let mut words = definition.split_whitespace();
            let name = words.next()?;
            let value = words.next()?.trim_end_matches('u').parse().ok()?;
            Some((name.to_owned(), value))
        })
        .collect()
}

#[test]
fn the_header_defines_the_same_values_as_the_library() {
    let library_values: [(&str, i64); 12] = [
        ("TFII_TRAY_ICON_STATUS_OK", TFII_TRAY_ICON_STATUS_OK.into()),
        (
            "TFII_TRAY_ICON_STATUS_NULL_DESTINATION",
            TFII_TRAY_ICON_STATUS_NULL_DESTINATION.into(),
        ),
        (
            "TFII_TRAY_ICON_STATUS_SIZE_OUT_OF_RANGE",
            TFII_TRAY_ICON_STATUS_SIZE_OUT_OF_RANGE.into(),
        ),
        (
            "TFII_TRAY_ICON_STATUS_DESTINATION_LENGTH_MISMATCH",
            TFII_TRAY_ICON_STATUS_DESTINATION_LENGTH_MISMATCH.into(),
        ),
        (
            "TFII_TRAY_ICON_STATUS_COLOUR_OUT_OF_RANGE",
            TFII_TRAY_ICON_STATUS_COLOUR_OUT_OF_RANGE.into(),
        ),
        (
            "TFII_TRAY_ICON_STATUS_UNKNOWN_STATE",
            TFII_TRAY_ICON_STATUS_UNKNOWN_STATE.into(),
        ),
        (
            "TFII_TRAY_ICON_STATUS_INTERNAL_FAILURE",
            TFII_TRAY_ICON_STATUS_INTERNAL_FAILURE.into(),
        ),
        (
            "TFII_TRAY_ICON_STATE_ACTIVE",
            TFII_TRAY_ICON_STATE_ACTIVE.into(),
        ),
        (
            "TFII_TRAY_ICON_STATE_MUTED",
            TFII_TRAY_ICON_STATE_MUTED.into(),
        ),
        (
            "TFII_TRAY_ICON_MINIMUM_PIXELS",
            TFII_TRAY_ICON_MINIMUM_PIXELS.into(),
        ),
        (
            "TFII_TRAY_ICON_MAXIMUM_PIXELS",
            TFII_TRAY_ICON_MAXIMUM_PIXELS.into(),
        ),
        (
            "TFII_TRAY_ICON_BYTES_PER_PIXEL",
            TFII_TRAY_ICON_BYTES_PER_PIXEL.into(),
        ),
    ];
    let header_values = header_definitions();
    for (name, library_value) in library_values {
        assert_eq!(header_values.get(name), Some(&library_value), "{name}");
    }
    assert_eq!(
        header_values.len(),
        library_values.len(),
        "the header defines a value the library does not: {header_values:?}"
    );
}

/// Collapses white space and writes `*` with no space on either side, so two
/// spellings of one declaration compare equal.
fn normalised(declaration: &str) -> String {
    declaration
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .replace(" *", "*")
        .replace("* ", "*")
        .replace("( ", "(")
        .replace(" )", ")")
}

/// Every function the header declares: each statement ending in `;` that
/// holds a parenthesis, outside comments and preprocessor lines.
fn header_declarations() -> BTreeSet<String> {
    let mut without_comments = String::new();
    let text = header_text();
    let mut rest = text.as_str();
    while let Some(comment_start) = rest.find("/*") {
        without_comments.push_str(&rest[..comment_start]);
        let after = &rest[comment_start..];
        let comment_end = after.find("*/").expect("every comment is closed");
        rest = &after[comment_end + 2..];
    }
    without_comments.push_str(rest);
    let code: String = without_comments
        .lines()
        .filter(|line| !line.trim_start().starts_with('#'))
        .filter(|line| !line.contains("extern \"C\" {") && line.trim() != "}")
        .collect::<Vec<_>>()
        .join(" ");
    code.split(';')
        .filter(|statement| statement.contains('('))
        .map(|statement| normalised(&format!("{};", statement.trim())))
        .collect()
}

/// The C type the header must use for each Rust type the ABI exposes.
fn c_type(rust_type: &str) -> String {
    match rust_type {
        "u32" => "uint32_t".to_owned(),
        "i32" => "int32_t".to_owned(),
        "usize" => "size_t".to_owned(),
        "*mut u8" => "uint8_t*".to_owned(),
        unknown => panic!("the ABI exposes {unknown}, which has no C type here"),
    }
}

/// Every exported function in `src/lib.rs`, written as its C declaration.
fn library_declarations() -> BTreeSet<String> {
    let source_path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src/lib.rs");
    let source = std::fs::read_to_string(&source_path).expect("reading src/lib.rs");
    let mut declarations = BTreeSet::new();
    for (signature_start, _) in source.match_indices("extern \"C\" fn ") {
        let signature = &source[signature_start + "extern \"C\" fn ".len()..];
        let body_start = signature.find('{').expect("every function has a body");
        let signature: String = signature[..body_start]
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        let (name, after_name) = signature.split_once('(').expect("a parameter list");
        let (parameters, return_part) = after_name.rsplit_once(')').expect("a closed list");
        let return_type = return_part.trim().trim_start_matches("->").trim();
        let parameters: Vec<String> = parameters
            .split(',')
            .map(str::trim)
            .filter(|parameter| !parameter.is_empty())
            .map(|parameter| {
                let (parameter_name, rust_type) =
                    parameter.split_once(':').expect("a typed parameter");
                format!("{} {}", c_type(rust_type.trim()), parameter_name.trim())
            })
            .collect();
        declarations.insert(normalised(&format!(
            "{} {}({});",
            c_type(return_type),
            name.trim(),
            parameters.join(", ")
        )));
    }
    declarations
}

#[test]
fn the_header_declares_exactly_the_exported_functions_with_their_types() {
    let library = library_declarations();
    assert_eq!(library.len(), 3, "exported functions found: {library:?}");
    assert_eq!(header_declarations(), library);
}
