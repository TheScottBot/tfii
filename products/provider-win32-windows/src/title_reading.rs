//! How a window's title is read when it may change while it is read
//! (section 9; datum 0.10: never a title cut short). Windows gives the
//! length first and the text after, so a title that grows in between would
//! be cut to the old length. [`read_title`] decides, from those two reads
//! alone, whether to accept the text, read again, or stop at the bound; the
//! Win32 layer only supplies the reads, so the decision is tested on any
//! platform.

/// The most UTF-16 units of a title read. A title of more units than this
/// has more than 2,048 characters, past the schema's title bound of 1,024,
/// so it is refused as past its bound rather than read whole.
pub const TITLE_READ_UNITS: usize = 4_097;

/// How many times a title that grew while it was read is read again.
pub const TITLE_READ_ATTEMPTS: usize = 3;

/// The window's title, read with `length_now`, which gives the title's
/// length in UTF-16 units as `GetWindowTextLengthW` does, and `text_into`,
/// which fills the buffer given, its terminating null included, and says
/// how many units it copied, as `GetWindowTextW` does.
///
/// Each read leaves one unit to spare beyond the length and its null, so a
/// title that grew since its length was read fills the spare and is read
/// again, at most [`TITLE_READ_ATTEMPTS`] times; still growing, it is
/// `None` for this read, never a truncated title. A title at or past
/// [`TITLE_READ_UNITS`] is read to that bound alone, which is past the
/// schema's bound whatever it holds, so the rule refuses it.
pub fn read_title(
    mut length_now: impl FnMut() -> usize,
    mut text_into: impl FnMut(&mut [u16]) -> usize,
) -> Option<String> {
    for _ in 0..TITLE_READ_ATTEMPTS {
        let length = length_now();
        if length == 0 {
            return None;
        }
        let past_bound = length >= TITLE_READ_UNITS;
        let capacity = if past_bound {
            TITLE_READ_UNITS + 1
        } else {
            length + 2
        };
        let mut units = vec![0_u16; capacity];
        let copied = text_into(&mut units).min(capacity);
        if copied == 0 {
            return None;
        }
        if past_bound || copied <= length {
            let end = units[..copied]
                .iter()
                .position(|unit| *unit == 0)
                .unwrap_or(copied);
            return Some(String::from_utf16_lossy(&units[..end]));
        }
    }
    None
}
