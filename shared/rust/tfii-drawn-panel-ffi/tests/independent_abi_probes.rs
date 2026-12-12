//! Independent probes of the tray icon's C ABI (test-T19), called as a hostile
//! or careless caller would: every length near the right one and the
//! extremes, null with every length, every size boundary and a sweep of all
//! sizes, unknown states, every colour bit above 24, and the order the
//! refusals are reported in. On every refusal the buffer, and a guard zone
//! around it, is untouched.
#![allow(unsafe_code)]

use std::ptr;

use tfii_drawn_panel_ffi::{
    TFII_TRAY_ICON_STATE_ACTIVE, TFII_TRAY_ICON_STATE_MUTED,
    TFII_TRAY_ICON_STATUS_COLOUR_OUT_OF_RANGE, TFII_TRAY_ICON_STATUS_DESTINATION_LENGTH_MISMATCH,
    TFII_TRAY_ICON_STATUS_NULL_DESTINATION, TFII_TRAY_ICON_STATUS_OK,
    TFII_TRAY_ICON_STATUS_SIZE_OUT_OF_RANGE, TFII_TRAY_ICON_STATUS_UNKNOWN_STATE,
    tfii_tray_icon_buffer_length, tfii_tray_icon_render, tfii_tray_icon_render_template_mask,
};
use tfii_tray_icon::{
    ThemeColour, TrayIconColours, TrayIconSize, TrayIconState, render_template_mask,
    render_tray_icon,
};

const PANEL_FILL: u32 = 0x0012_131c;
const OUTLINE_COLOUR: u32 = 0x00f5_9ef3;
const PRIMARY_TEXT: u32 = 0x00f8_94f8;
const GUARD_BYTE: u8 = 0x5a;
/// Bytes of guard kept before and after the part of the buffer passed in.
const GUARD_BYTES: usize = 64;

/// A buffer with a guard zone on each side; only the middle is passed in.
struct GuardedBuffer {
    whole: Vec<u8>,
    passed_length: usize,
}

impl GuardedBuffer {
    fn new(passed_length: usize) -> Self {
        Self {
            whole: vec![GUARD_BYTE; passed_length + 2 * GUARD_BYTES],
            passed_length,
        }
    }

    fn pointer(&mut self) -> *mut u8 {
        self.whole[GUARD_BYTES..].as_mut_ptr()
    }

    fn passed(&self) -> &[u8] {
        &self.whole[GUARD_BYTES..GUARD_BYTES + self.passed_length]
    }

    fn untouched(&self) -> bool {
        self.whole.iter().all(|byte| *byte == GUARD_BYTE)
    }

    fn guards_untouched(&self) -> bool {
        self.whole[..GUARD_BYTES]
            .iter()
            .chain(&self.whole[GUARD_BYTES + self.passed_length..])
            .all(|byte| *byte == GUARD_BYTE)
    }
}

/// One guarded buffer for the icon and one for the template mask, so a
/// mask drawn after a refused icon cannot hide the refusal.
struct GuardedPair {
    icon: GuardedBuffer,
    mask: GuardedBuffer,
}

impl GuardedPair {
    fn new(passed_length: usize) -> Self {
        Self {
            icon: GuardedBuffer::new(passed_length),
            mask: GuardedBuffer::new(passed_length),
        }
    }

    fn untouched(&self) -> bool {
        self.icon.untouched() && self.mask.untouched()
    }

    fn guards_untouched(&self) -> bool {
        self.icon.guards_untouched() && self.mask.guards_untouched()
    }
}

/// Calls both drawing functions with a claimed length that may differ from
/// the real one, which is safe only because a claim other than the icon's
/// length must be refused before any byte is touched. Returns both statuses.
///
/// # Safety
///
/// `claimed_length` either equals the guarded buffer's passed length, or is
/// a length the functions must refuse for this size.
unsafe fn draw_both(
    size_pixels: u32,
    colours: [u32; 3],
    state: u32,
    buffers: &mut GuardedPair,
    claimed_length: usize,
) -> (i32, i32) {
    let icon_pointer = buffers.icon.pointer();
    let mask_pointer = buffers.mask.pointer();
    // SAFETY: passed on from this function's contract.
    unsafe {
        (
            tfii_tray_icon_render(
                size_pixels,
                colours[0],
                colours[1],
                colours[2],
                state,
                icon_pointer,
                claimed_length,
            ),
            tfii_tray_icon_render_template_mask(size_pixels, state, mask_pointer, claimed_length),
        )
    }
}

const THYME: [u32; 3] = [PANEL_FILL, OUTLINE_COLOUR, PRIMARY_TEXT];

#[test]
fn every_wrong_length_near_and_far_is_refused_and_nothing_is_written() {
    for size_pixels in [8, 9, 16, 22, 255, 256] {
        let exact = tfii_tray_icon_buffer_length(size_pixels);
        for claimed_length in [
            0,
            1,
            exact - 4,
            exact - 1,
            exact + 1,
            exact + 4,
            exact * 2,
            usize::MAX / 2,
            usize::MAX - 3,
            usize::MAX,
        ] {
            let mut buffer = GuardedPair::new(exact);
            for state in [TFII_TRAY_ICON_STATE_ACTIVE, TFII_TRAY_ICON_STATE_MUTED] {
                // SAFETY: every claimed length differs from the icon's, so it
                // must be refused before the pointer is used.
                let statuses =
                    unsafe { draw_both(size_pixels, THYME, state, &mut buffer, claimed_length) };
                assert_eq!(
                    statuses,
                    (
                        TFII_TRAY_ICON_STATUS_DESTINATION_LENGTH_MISMATCH,
                        TFII_TRAY_ICON_STATUS_DESTINATION_LENGTH_MISMATCH
                    ),
                    "{size_pixels} claiming {claimed_length}"
                );
            }
            assert!(
                buffer.untouched(),
                "{size_pixels} claiming {claimed_length}"
            );
        }
    }
}

#[test]
fn null_is_refused_with_every_length_size_and_state() {
    for size_pixels in [0, 7, 8, 256, 257, u32::MAX] {
        for state in [0, 1, 2, u32::MAX] {
            for claimed_length in [0, 1, 256, tfii_tray_icon_buffer_length(8), usize::MAX] {
                // SAFETY: null is the case under test and must be refused.
                let statuses = unsafe {
                    (
                        tfii_tray_icon_render(
                            size_pixels,
                            u32::MAX,
                            u32::MAX,
                            u32::MAX,
                            state,
                            ptr::null_mut(),
                            claimed_length,
                        ),
                        tfii_tray_icon_render_template_mask(
                            size_pixels,
                            state,
                            ptr::null_mut(),
                            claimed_length,
                        ),
                    )
                };
                assert_eq!(
                    statuses,
                    (
                        TFII_TRAY_ICON_STATUS_NULL_DESTINATION,
                        TFII_TRAY_ICON_STATUS_NULL_DESTINATION
                    ),
                    "{size_pixels} {state} {claimed_length}: null is reported first"
                );
            }
        }
    }
}

#[test]
fn every_size_from_zero_past_the_maximum_is_drawn_or_refused_exactly() {
    let colours = TrayIconColours {
        panel_fill: ThemeColour::from_packed_rgb(PANEL_FILL).expect("24 bits"),
        outline_colour: ThemeColour::from_packed_rgb(OUTLINE_COLOUR).expect("24 bits"),
        primary_text: ThemeColour::from_packed_rgb(PRIMARY_TEXT).expect("24 bits"),
    };
    for size_pixels in (0..=300).chain([
        u32::from(u16::MAX),
        u32::from(u16::MAX) + 1,
        1 << 31,
        u32::MAX - 1,
        u32::MAX,
    ]) {
        let length = tfii_tray_icon_buffer_length(size_pixels);
        if !(8..=256).contains(&size_pixels) {
            assert_eq!(length, 0, "{size_pixels}");
            let mut buffer = GuardedPair::new(1024);
            for claimed_length in [0, 1024] {
                // SAFETY: the size is out of range, so it must be refused
                // before the pointer is used; 1024 is also the real length.
                let statuses = unsafe {
                    draw_both(
                        size_pixels,
                        THYME,
                        TFII_TRAY_ICON_STATE_ACTIVE,
                        &mut buffer,
                        claimed_length,
                    )
                };
                assert_eq!(
                    statuses,
                    (
                        TFII_TRAY_ICON_STATUS_SIZE_OUT_OF_RANGE,
                        TFII_TRAY_ICON_STATUS_SIZE_OUT_OF_RANGE
                    ),
                    "{size_pixels}"
                );
            }
            assert!(buffer.untouched(), "{size_pixels}");
            continue;
        }
        let side_length = usize::try_from(size_pixels).expect("small");
        assert_eq!(length, side_length * side_length * 4, "{size_pixels}");
        let size = TrayIconSize::new(size_pixels).expect("in range");
        for (abi_state, state) in [
            (TFII_TRAY_ICON_STATE_ACTIVE, TrayIconState::Active),
            (TFII_TRAY_ICON_STATE_MUTED, TrayIconState::Muted),
        ] {
            let mut buffers = GuardedPair::new(length);
            // SAFETY: the claimed length is the passed length.
            let statuses =
                unsafe { draw_both(size_pixels, THYME, abi_state, &mut buffers, length) };
            assert_eq!(
                statuses,
                (TFII_TRAY_ICON_STATUS_OK, TFII_TRAY_ICON_STATUS_OK)
            );
            assert!(buffers.guards_untouched(), "{size_pixels}");
            assert_eq!(
                buffers.icon.passed(),
                render_tray_icon(size, &colours, state).pixels()
            );
            assert_eq!(
                buffers.mask.passed(),
                render_template_mask(size, state).pixels()
            );
        }
    }
}

#[test]
fn every_state_but_the_two_is_refused_and_nothing_is_written() {
    let length = tfii_tray_icon_buffer_length(16);
    let mut buffer = GuardedPair::new(length);
    for state in (2..=1024).chain([1 << 31, u32::MAX - 1, u32::MAX]) {
        // SAFETY: the claimed length is the passed length.
        let statuses = unsafe { draw_both(16, THYME, state, &mut buffer, length) };
        assert_eq!(
            statuses,
            (
                TFII_TRAY_ICON_STATUS_UNKNOWN_STATE,
                TFII_TRAY_ICON_STATUS_UNKNOWN_STATE
            ),
            "state {state}"
        );
    }
    assert!(buffer.untouched());
}

#[test]
fn every_colour_bit_above_twenty_four_is_refused_in_every_position() {
    let length = tfii_tray_icon_buffer_length(16);
    let mut buffer = GuardedPair::new(length);
    for bit in 24..32 {
        for position in 0..3 {
            let mut colours = [0x00ff_ffff; 3];
            colours[position] |= 1 << bit;
            // SAFETY: the claimed length is the passed length.
            let status = unsafe {
                draw_both(16, colours, TFII_TRAY_ICON_STATE_MUTED, &mut buffer, length).0
            };
            assert_eq!(
                status, TFII_TRAY_ICON_STATUS_COLOUR_OUT_OF_RANGE,
                "bit {bit} of colour {position}"
            );
        }
    }
    assert!(buffer.icon.untouched());
    // The largest colour is accepted.
    // SAFETY: the claimed length is the passed length.
    let status = unsafe {
        draw_both(
            16,
            [0x00ff_ffff; 3],
            TFII_TRAY_ICON_STATE_ACTIVE,
            &mut buffer,
            length,
        )
        .0
    };
    assert_eq!(status, TFII_TRAY_ICON_STATUS_OK);
}

#[test]
fn refusals_are_reported_in_the_documented_order_and_every_one_leaves_the_buffer() {
    let length = tfii_tray_icon_buffer_length(16);
    let bad_colours = [u32::MAX; 3];
    // Size before length: an out of range size with any length says size.
    let mut buffer = GuardedPair::new(length);
    // SAFETY: every call here is refused before the pointer is used.
    unsafe {
        assert_eq!(
            draw_both(257, bad_colours, 9, &mut buffer, 3),
            (
                TFII_TRAY_ICON_STATUS_SIZE_OUT_OF_RANGE,
                TFII_TRAY_ICON_STATUS_SIZE_OUT_OF_RANGE
            )
        );
        // Length before state and colour.
        assert_eq!(
            draw_both(16, bad_colours, 9, &mut buffer, length - 1),
            (
                TFII_TRAY_ICON_STATUS_DESTINATION_LENGTH_MISMATCH,
                TFII_TRAY_ICON_STATUS_DESTINATION_LENGTH_MISMATCH
            )
        );
        // State before colour.
        assert_eq!(
            draw_both(16, bad_colours, 9, &mut buffer, length).0,
            TFII_TRAY_ICON_STATUS_UNKNOWN_STATE
        );
    }
    assert!(buffer.untouched());
}

#[test]
fn a_fuzz_like_sweep_of_every_argument_never_panics_and_never_writes_when_refused() {
    let mut generator: u64 = 0x2545_f491_4f6c_dd1d;
    let mut next = || {
        generator ^= generator << 13;
        generator ^= generator >> 7;
        generator ^= generator << 17;
        generator
    };
    let interesting_sizes = [0, 7, 8, 9, 16, 255, 256, 257, u32::MAX];
    for _ in 0..1_000 {
        let draw = next();
        let size_pixels = if draw & 1 == 0 {
            interesting_sizes[usize::try_from((draw >> 1) % 9).expect("small")]
        } else {
            u32::try_from((draw >> 8) % 300).expect("small")
        };
        let state = u32::try_from(next() % 4).expect("small");
        let colours = [next(), next(), next()].map(|value| {
            if value.trailing_zeros() >= 2 {
                u32::try_from(value >> 32).expect("32 bits")
            } else {
                u32::try_from((value >> 32) & 0x00ff_ffff).expect("24 bits")
            }
        });
        let exact = tfii_tray_icon_buffer_length(size_pixels);
        let passed_length = usize::try_from(next() % 300_000).expect("small");
        let claimed_length = if next() % 3 == 0 {
            exact
        } else {
            passed_length
        };
        let mut buffers = GuardedPair::new(passed_length.max(claimed_length));
        // SAFETY: the claimed length is at most the passed length, which is
        // allocated, so even a call that writes stays in bounds.
        let (icon_status, mask_status) =
            unsafe { draw_both(size_pixels, colours, state, &mut buffers, claimed_length) };
        let context = format!("{size_pixels} {state} {colours:x?} {claimed_length}");
        assert!(buffers.guards_untouched(), "{context}");
        if icon_status != TFII_TRAY_ICON_STATUS_OK {
            assert!(buffers.icon.untouched(), "{context}");
        }
        if mask_status != TFII_TRAY_ICON_STATUS_OK {
            assert!(buffers.mask.untouched(), "{context}");
        }
    }
}

/// The exported functions with exactly the C types the header gives them:
/// `uint32_t` as `u32`, `int32_t` as `i32`, `size_t` as `usize` and
/// `uint8_t *` as `*mut u8`. A changed parameter or return type in the
/// library fails to compile here, whatever the header says.
type BufferLengthFunction = extern "C" fn(u32) -> usize;
type RenderFunction = unsafe extern "C" fn(u32, u32, u32, u32, u32, *mut u8, usize) -> i32;
type RenderTemplateMaskFunction = unsafe extern "C" fn(u32, u32, *mut u8, usize) -> i32;

#[test]
fn the_header_declares_exactly_the_functions_the_library_exports_with_their_c_types() {
    let exported: [(&str, usize); 3] = [
        (
            "tfii_tray_icon_buffer_length",
            tfii_tray_icon_buffer_length as BufferLengthFunction as usize,
        ),
        (
            "tfii_tray_icon_render",
            tfii_tray_icon_render as RenderFunction as usize,
        ),
        (
            "tfii_tray_icon_render_template_mask",
            tfii_tray_icon_render_template_mask as RenderTemplateMaskFunction as usize,
        ),
    ];
    let header_path =
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("include/tfii_drawn_panel_ffi.h");
    let header = std::fs::read_to_string(&header_path).expect("the header is readable");
    // Every identifier in the header that names a function: a `tfii_` word
    // directly before an opening parenthesis.
    let pieces: Vec<&str> = header.split('(').collect();
    let mut declared: Vec<&str> = pieces[..pieces.len() - 1]
        .iter()
        .filter_map(|piece| {
            piece
                .rsplit(|character: char| !(character.is_ascii_alphanumeric() || character == '_'))
                .next()
        })
        .filter(|name| name.starts_with("tfii_"))
        .collect();
    declared.sort_unstable();
    declared.dedup();
    let mut expected: Vec<&str> = exported.iter().map(|(name, _)| *name).collect();
    expected.sort_unstable();
    assert_eq!(declared, expected);
    assert!(
        !header.contains("#if 0"),
        "a declaration could be hidden from the compiler"
    );
}
