//! The C ABI over two rules the panels share with the rest of tfii, so the
//! panels' C# and Swift reach each one where it already lives instead of
//! holding a copy (datum 0.7): lending the foreground before a focus
//! (section 9, WD23), decided in `tfii-foreground-lending`, whose one
//! `AllowSetForegroundWindow` call is the one a consumer makes; and the
//! displayable text rule for provider text (section 13, F1), in
//! `tfii-displayable-text`. `include/tfii_panel_rules.h` declares them, and
//! `tests/panel_rules_abi.rs` keeps it equal to this file.
//!
//! As in the rest of this crate, every argument is checked before it is
//! read, every function returns a status, and a panic never crosses the ABI.

use tfii_foreground_lending::{ForegroundLender, Lending, lend_foreground, platform_lender};
use tfii_protocol::generated::{ProviderId, ProviderSummaryList};

use crate::guarded;

/// The right was lent to the process written to `lent_process_id`.
pub const TFII_LENDING_LENT: i32 = 0;
/// Windows refused to lend to the process written to `lent_process_id`,
/// most often because the caller does not hold the foreground.
pub const TFII_LENDING_REFUSED: i32 = 1;
/// No process is known for the provider: it is not listed, has no live
/// session or more than one, or its session carries no process id, process
/// 0, or the value meaning every process. Nothing was lent.
pub const TFII_LENDING_NO_PROCESS_KNOWN: i32 = 2;
/// This platform has no foreground lock to lend through (macOS); nothing
/// was lent and nothing needed to be.
pub const TFII_LENDING_NO_LENDER: i32 = 3;
/// A pointer was null with a length, the provider id is not a valid
/// `ProviderId`, or the providers are not a valid `ProviderSummaryList`.
pub const TFII_LENDING_INVALID_ARGUMENT: i32 = 4;
/// A fault inside the library was caught before it could cross the ABI.
pub const TFII_LENDING_INTERNAL_FAILURE: i32 = 5;

/// The text was written to the destination.
pub const TFII_DISPLAYABLE_TEXT_OK: i32 = 0;
/// A pointer was null with a length, or the text is not UTF-8.
pub const TFII_DISPLAYABLE_TEXT_INVALID_ARGUMENT: i32 = 1;
/// The destination is shorter than the text shown; since the rule only
/// removes characters, a destination as long as the text is always enough.
pub const TFII_DISPLAYABLE_TEXT_DESTINATION_TOO_SMALL: i32 = 2;
/// A fault inside the library was caught before it could cross the ABI.
pub const TFII_DISPLAYABLE_TEXT_INTERNAL_FAILURE: i32 = 3;

/// The longest providers listing read, in bytes: the protocol's largest
/// message, which the listing arrived in, checked before it is copied.
pub const TFII_LENDING_MAXIMUM_PROVIDERS_BYTES: usize = 4_194_304;

/// The caller's bytes as a slice. A null pointer with length 0 is the empty
/// slice; with any other length it is refused, as is a length no slice can
/// have.
///
/// # Safety
///
/// A non-null `start` is valid for reads of `length` bytes, unchanged for
/// the call's duration.
unsafe fn caller_bytes<'call>(start: *const u8, length: usize) -> Option<&'call [u8]> {
    if start.is_null() {
        return (length == 0).then_some(&[]);
    }
    isize::try_from(length).ok()?;
    // SAFETY: `start` is non-null and, by this function's contract, valid
    // and unchanged for `length` bytes, which is at most `isize::MAX`; `u8`
    // has no alignment or validity requirement.
    Some(unsafe { std::slice::from_raw_parts(start, length) })
}

/// Lends the foreground before a focus, as section 9 says, to the process of
/// the live session of the provider whose id is `provider_id` (UTF-8), read
/// from `providers_json`, the `providers` array of a `providers.list`
/// result (protocol 0.2). Returns a `TFII_LENDING_` value; on `LENT` and
/// `REFUSED` the process is written to `lent_process_id`, and on every other
/// value 0 is. Whatever it returns, the caller sends `focus`.
///
/// # Safety
///
/// Each pointer is null, which is refused unless its length is 0, or valid
/// for its length in bytes; `lent_process_id` is null or valid for one
/// write. None is used by anything else during the call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tfii_lend_foreground(
    provider_id: *const u8,
    provider_id_length: usize,
    providers_json: *const u8,
    providers_json_length: usize,
    lent_process_id: *mut u32,
) -> i32 {
    let lend = || {
        // SAFETY: this function's contract, passed on unchanged.
        let (provider, providers) = unsafe {
            (
                caller_bytes(provider_id, provider_id_length),
                caller_bytes(providers_json, providers_json_length),
            )
        };
        let lender = platform_lender();
        lend_with(
            lender
                .as_ref()
                .map(|lender| lender as &dyn ForegroundLender),
            provider,
            providers,
        )
    };
    // SAFETY: `lent_process_id` is null or valid for one write, by this
    // function's contract.
    unsafe { with_output_zeroed_first(lent_process_id, TFII_LENDING_INTERNAL_FAILURE, lend) }
}

/// The body of [`tfii_lend_foreground`] once its pointers are slices, with
/// the lender passed in so it is tested with a double on every platform.
/// Gives the status and the process to report.
#[must_use]
pub fn lend_with(
    lender: Option<&dyn ForegroundLender>,
    provider_id: Option<&[u8]>,
    providers_json: Option<&[u8]>,
) -> (i32, u32) {
    let invalid = (TFII_LENDING_INVALID_ARGUMENT, 0);
    let (Some(provider_id), Some(providers_json)) = (provider_id, providers_json) else {
        return invalid;
    };
    if providers_json.len() > TFII_LENDING_MAXIMUM_PROVIDERS_BYTES {
        return invalid;
    }
    let Some(provider) = std::str::from_utf8(provider_id)
        .ok()
        .and_then(|text| ProviderId::try_from(text).ok())
    else {
        return invalid;
    };
    let Ok(providers) = serde_json::from_slice::<ProviderSummaryList>(providers_json) else {
        return invalid;
    };
    let Some(lender) = lender else {
        return (TFII_LENDING_NO_LENDER, 0);
    };
    match lend_foreground(lender, &provider, providers.as_slice()) {
        Lending::Lent { process_id } => (TFII_LENDING_LENT, process_id),
        Lending::Refused { process_id } => (TFII_LENDING_REFUSED, process_id),
        Lending::NoProcessKnown => (TFII_LENDING_NO_PROCESS_KNOWN, 0),
    }
}

/// Writes `text` (UTF-8) as it may be shown, by the shared rule, to
/// `destination`, and its length in bytes to `written_length`. Returns a
/// `TFII_DISPLAYABLE_TEXT_` value; on any but `OK` nothing is written to
/// the destination and 0 to `written_length`.
///
/// # Safety
///
/// `text` is null, which is refused unless `text_length` is 0, or valid for
/// reads of `text_length` bytes; `destination` likewise for writes of
/// `destination_capacity` bytes, not overlapping `text`; `written_length`
/// is null or valid for one write. None is used by anything else during
/// the call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tfii_displayable_text(
    text: *const u8,
    text_length: usize,
    destination: *mut u8,
    destination_capacity: usize,
    written_length: *mut usize,
) -> i32 {
    let show = || {
        // SAFETY: this function's contract, passed on unchanged.
        let source = unsafe { caller_bytes(text, text_length) };
        let shown = match displayable_bytes(source) {
            Ok(shown) => shown,
            Err(status) => return (status, 0),
        };
        if shown.is_empty() {
            return (TFII_DISPLAYABLE_TEXT_OK, 0);
        }
        if destination.is_null()
            || isize::try_from(destination_capacity).is_err()
            || shown.len() > destination_capacity
        {
            return (TFII_DISPLAYABLE_TEXT_DESTINATION_TOO_SMALL, 0);
        }
        // SAFETY: `destination` is non-null and, by this function's
        // contract, valid for writes of `destination_capacity` bytes, of
        // which `shown.len()` are written; `shown` is this function's own
        // allocation, so the two do not overlap.
        unsafe {
            std::ptr::copy_nonoverlapping(shown.as_ptr(), destination, shown.len());
        }
        (TFII_DISPLAYABLE_TEXT_OK, shown.len())
    };
    // SAFETY: `written_length` is null or valid for one write, by this
    // function's contract.
    unsafe {
        with_output_zeroed_first(written_length, TFII_DISPLAYABLE_TEXT_INTERNAL_FAILURE, show)
    }
}

/// The rule itself, on the caller's bytes once they are a slice.
///
/// # Errors
///
/// `TFII_DISPLAYABLE_TEXT_INVALID_ARGUMENT` for a refused pointer or text
/// that is not UTF-8.
pub fn displayable_bytes(source: Option<&[u8]>) -> Result<String, i32> {
    source
        .and_then(|bytes| std::str::from_utf8(bytes).ok())
        .map(tfii_displayable_text::displayable)
        .ok_or(TFII_DISPLAYABLE_TEXT_INVALID_ARGUMENT)
}

/// Runs `body`, which gives a status and the value to report, and writes
/// that value to `output`. A panic is caught and reported as `on_panic`.
/// `output` is set to zero before anything else, so a caught fault leaves
/// the 0 the header promises for every status but success.
///
/// # Safety
///
/// `output` is null or valid for writes, used by nothing else during the
/// call.
pub unsafe fn with_output_zeroed_first<Reported: Copy + Default>(
    output: *mut Reported,
    on_panic: i32,
    body: impl FnOnce() -> (i32, Reported),
) -> i32 {
    let report = |reported: Reported| {
        if !output.is_null() {
            // SAFETY: non-null, and by this function's contract valid for
            // writes and used by nothing else during the call.
            unsafe { output.write(reported) };
        }
    };
    report(Reported::default());
    let (status, reported) = guarded((on_panic, Reported::default()), body);
    report(reported);
    status
}
