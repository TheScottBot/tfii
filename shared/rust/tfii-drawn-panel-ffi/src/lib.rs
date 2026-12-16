//! The C ABI over tfii's drawn panel and tray icon (specification section 3,
//! WD21), linked into both panel apps: the macOS panel's Swift and the
//! Windows panel's C#. The tray icon is here; the drawn panel is in
//! `drawn_panel`; lending the foreground and the displayable text rule,
//! which the Windows panel reaches here rather than copying, are in
//! `panel_rules`. `include/tfii_drawn_panel_ffi.h` declares the tray icon's
//! functions and values for the apps, `include/tfii_drawn_panel.h` the drawn
//! panel's, and tests keep each equal to its source.
//!
//! Every function checks its arguments and returns a status rather than
//! drawing something else: a size is never clamped, a buffer of another
//! length is never written, and an unknown state is never read as either
//! state (datum 0.10). On any status but success the buffer is untouched,
//! but for a caught panic, which may come after drawing began. A panic
//! never crosses the ABI: each function catches one and returns a status of
//! its own, or 0 for a length.
//!
//! This crate is on the unsafe allowlist (section 3), for two reasons only:
//! exporting unmangled symbols, and turning the caller's pointer and length
//! into a slice in `caller_buffer`, and in `drawn_panel` and `panel_rules`
//! each pointer their callers pass. Everything else is the safe
//! `tfii-tray-icon` and `tfii-drawn-panel` API.
#![allow(unsafe_code)]

pub mod drawn_panel;
pub mod panel_rules;

pub use drawn_panel::*;
pub use panel_rules::*;

use tfii_tray_icon::{
    BYTES_PER_PIXEL, MAXIMUM_TRAY_ICON_PIXELS, MINIMUM_TRAY_ICON_PIXELS, ThemeColour,
    TrayIconColours, TrayIconError, TrayIconSize, TrayIconState, render_template_mask_into,
    render_tray_icon_into,
};

/// The buffer was drawn.
pub const TFII_TRAY_ICON_STATUS_OK: i32 = 0;
/// The destination pointer was null.
pub const TFII_TRAY_ICON_STATUS_NULL_DESTINATION: i32 = 1;
/// The size lay outside the bounds.
pub const TFII_TRAY_ICON_STATUS_SIZE_OUT_OF_RANGE: i32 = 2;
/// The destination's length was not exactly the icon's.
pub const TFII_TRAY_ICON_STATUS_DESTINATION_LENGTH_MISMATCH: i32 = 3;
/// A colour had bits set above its 24 bits of red, green and blue.
pub const TFII_TRAY_ICON_STATUS_COLOUR_OUT_OF_RANGE: i32 = 4;
/// The state was neither active nor muted.
pub const TFII_TRAY_ICON_STATUS_UNKNOWN_STATE: i32 = 5;
/// A fault inside the library was caught before it could cross the ABI;
/// the destination may hold part of an icon, to be discarded.
pub const TFII_TRAY_ICON_STATUS_INTERNAL_FAILURE: i32 = 6;

/// Runs an exported function's body, giving `on_panic` in place of a panic
/// unwinding into the caller's frames, where it would abort the app.
pub(crate) fn guarded<Value>(on_panic: Value, body: impl FnOnce() -> Value) -> Value {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(body)).unwrap_or(on_panic)
}

/// The state is passed as a number, not a Rust enum, so a value the caller
/// should not have sent is refused instead of being undefined behaviour.
pub const TFII_TRAY_ICON_STATE_ACTIVE: u32 = 0;
pub const TFII_TRAY_ICON_STATE_MUTED: u32 = 1;

pub const TFII_TRAY_ICON_MINIMUM_PIXELS: u32 = MINIMUM_TRAY_ICON_PIXELS;
pub const TFII_TRAY_ICON_MAXIMUM_PIXELS: u32 = MAXIMUM_TRAY_ICON_PIXELS;
#[expect(
    clippy::cast_possible_truncation,
    reason = "four bytes a pixel fits any integer"
)]
pub const TFII_TRAY_ICON_BYTES_PER_PIXEL: u32 = BYTES_PER_PIXEL as u32;

fn status_for(refusal: TrayIconError) -> i32 {
    match refusal {
        TrayIconError::SizeOutOfRange { .. } => TFII_TRAY_ICON_STATUS_SIZE_OUT_OF_RANGE,
        TrayIconError::ColourOutOfRange { .. } => TFII_TRAY_ICON_STATUS_COLOUR_OUT_OF_RANGE,
        TrayIconError::DestinationLengthMismatch { .. } => {
            TFII_TRAY_ICON_STATUS_DESTINATION_LENGTH_MISMATCH
        }
    }
}

fn state_from_abi(state: u32) -> Result<TrayIconState, i32> {
    match state {
        TFII_TRAY_ICON_STATE_ACTIVE => Ok(TrayIconState::Active),
        TFII_TRAY_ICON_STATE_MUTED => Ok(TrayIconState::Muted),
        _ => Err(TFII_TRAY_ICON_STATUS_UNKNOWN_STATE),
    }
}

/// Checks the size and the destination before any memory is touched: null
/// first, then a length no slice can have, then the size, then that the
/// length is exactly the icon's.
fn checked_destination_length(
    size_pixels: u32,
    destination: *mut u8,
    destination_length: usize,
) -> Result<TrayIconSize, i32> {
    if destination.is_null() {
        return Err(TFII_TRAY_ICON_STATUS_NULL_DESTINATION);
    }
    // `slice::from_raw_parts_mut` requires a length of at most `isize::MAX`
    // bytes. The exact length check below already implies it, but the
    // bound is refused here on its own, so the slice's precondition never
    // rests on a check that a later change might loosen.
    if isize::try_from(destination_length).is_err() {
        return Err(TFII_TRAY_ICON_STATUS_DESTINATION_LENGTH_MISMATCH);
    }
    let size = TrayIconSize::new(size_pixels).map_err(status_for)?;
    if destination_length != size.buffer_length() {
        return Err(TFII_TRAY_ICON_STATUS_DESTINATION_LENGTH_MISMATCH);
    }
    Ok(size)
}

/// The caller's buffer as a slice, once `checked_destination_length` has
/// passed it.
///
/// # Safety
///
/// `destination` is not null and is valid for reads and writes of
/// `destination_length` bytes, and nothing else reads or writes that memory
/// until the call returns. The panel apps meet this by passing a buffer they
/// allocated at exactly [`tfii_tray_icon_buffer_length`] bytes and do not
/// share across threads while drawing.
unsafe fn caller_buffer<'call>(destination: *mut u8, destination_length: usize) -> &'call mut [u8] {
    // SAFETY: the pointer is non-null (checked by the caller of this
    // function), valid and unaliased for `destination_length` bytes (this
    // function's contract, passed on from the exported function's), and `u8`
    // has no alignment or validity requirement. The length was refused
    // above `isize::MAX` by `checked_destination_length`, and equals a
    // checked icon size's buffer length, at most 256 by 256 by 4 bytes.
    unsafe { std::slice::from_raw_parts_mut(destination, destination_length) }
}

/// The length in bytes of a buffer for an icon of `size_pixels`, or 0 when
/// the size lies outside the bounds or a panic was caught. No icon is 0
/// bytes, so 0 is never a valid length.
#[unsafe(no_mangle)]
pub extern "C" fn tfii_tray_icon_buffer_length(size_pixels: u32) -> usize {
    guarded(0, || {
        TrayIconSize::new(size_pixels).map_or(0, TrayIconSize::buffer_length)
    })
}

/// Draws the tray icon in the theme's colours, each `0xRRGGBB`, into
/// `destination`: top row first, four bytes a pixel, blue, green, red and
/// alpha, premultiplied. Returns a `TFII_TRAY_ICON_STATUS_` value.
///
/// # Safety
///
/// `destination` is null, which is refused, or valid for reads and writes of
/// `destination_length` bytes and not accessed by anything else during the
/// call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tfii_tray_icon_render(
    size_pixels: u32,
    panel_fill_rgb: u32,
    outline_colour_rgb: u32,
    primary_text_rgb: u32,
    state: u32,
    destination: *mut u8,
    destination_length: usize,
) -> i32 {
    guarded(TFII_TRAY_ICON_STATUS_INTERNAL_FAILURE, || {
        // SAFETY: this function's contract, passed on unchanged.
        unsafe {
            render_checked(
                size_pixels,
                [panel_fill_rgb, outline_colour_rgb, primary_text_rgb],
                state,
                destination,
                destination_length,
            )
        }
    })
}

/// The body of `tfii_tray_icon_render`, run under `guarded`.
///
/// # Safety
///
/// As for [`tfii_tray_icon_render`].
unsafe fn render_checked(
    size_pixels: u32,
    [panel_fill_rgb, outline_colour_rgb, primary_text_rgb]: [u32; 3],
    state: u32,
    destination: *mut u8,
    destination_length: usize,
) -> i32 {
    let checked = checked_destination_length(size_pixels, destination, destination_length)
        .and_then(|size| {
            let state = state_from_abi(state)?;
            let colours = TrayIconColours {
                panel_fill: ThemeColour::from_packed_rgb(panel_fill_rgb).map_err(status_for)?,
                outline_colour: ThemeColour::from_packed_rgb(outline_colour_rgb)
                    .map_err(status_for)?,
                primary_text: ThemeColour::from_packed_rgb(primary_text_rgb).map_err(status_for)?,
            };
            Ok((size, state, colours))
        });
    let (size, state, colours) = match checked {
        Ok(checked) => checked,
        Err(status) => return status,
    };
    // SAFETY: `checked_destination_length` refused a null pointer and any
    // length but the icon's, and this function's own contract gives the rest.
    let buffer = unsafe { caller_buffer(destination, destination_length) };
    render_tray_icon_into(size, &colours, state, buffer)
        .map_or_else(status_for, |()| TFII_TRAY_ICON_STATUS_OK)
}

/// Draws the interrobang alone as a template mask for macOS, used with the
/// System theme: the same layout as `tfii_tray_icon_render`, with every
/// colour byte 0 and the shape in alpha. Returns a `TFII_TRAY_ICON_STATUS_`
/// value.
///
/// # Safety
///
/// As for [`tfii_tray_icon_render`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tfii_tray_icon_render_template_mask(
    size_pixels: u32,
    state: u32,
    destination: *mut u8,
    destination_length: usize,
) -> i32 {
    guarded(TFII_TRAY_ICON_STATUS_INTERNAL_FAILURE, || {
        let checked = checked_destination_length(size_pixels, destination, destination_length)
            .and_then(|size| Ok((size, state_from_abi(state)?)));
        let (size, state) = match checked {
            Ok(checked) => checked,
            Err(status) => return status,
        };
        // SAFETY: as in `tfii_tray_icon_render`.
        let buffer = unsafe { caller_buffer(destination, destination_length) };
        render_template_mask_into(size, state, buffer)
            .map_or_else(status_for, |()| TFII_TRAY_ICON_STATUS_OK)
    })
}

#[cfg(test)]
mod tests {
    use super::{TFII_TRAY_ICON_STATUS_INTERNAL_FAILURE, TFII_TRAY_ICON_STATUS_OK, guarded};

    /// A panic inside the tray icon's functions never crosses the ABI: it
    /// is caught and returned as the given value, a status of its own.
    #[test]
    fn a_panic_within_a_tray_icon_call_is_returned_as_a_status() {
        let caught = guarded(TFII_TRAY_ICON_STATUS_INTERNAL_FAILURE, || {
            panic!("a fault planted by the test")
        });
        assert_eq!(caught, TFII_TRAY_ICON_STATUS_INTERNAL_FAILURE);
        assert_eq!(
            guarded(TFII_TRAY_ICON_STATUS_INTERNAL_FAILURE, || {
                TFII_TRAY_ICON_STATUS_OK
            }),
            TFII_TRAY_ICON_STATUS_OK
        );
    }
}
