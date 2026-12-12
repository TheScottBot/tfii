use std::fmt;

use crate::{MAXIMUM_TRAY_ICON_PIXELS, MINIMUM_TRAY_ICON_PIXELS};

/// Every way a tray icon request is refused. Nothing is clamped or truncated
/// (datum 0.10): a caller that asks for something else is told so.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrayIconError {
    /// The requested size lies outside
    /// [`MINIMUM_TRAY_ICON_PIXELS`]..=[`MAXIMUM_TRAY_ICON_PIXELS`].
    SizeOutOfRange { requested_pixels: u32 },
    /// A packed colour has bits set above its 24 bits of red, green and blue.
    /// Theme colours are opaque, so there is no alpha to carry there.
    ColourOutOfRange { packed_value: u32 },
    /// A caller's buffer is not exactly the length the icon needs. A longer
    /// buffer is refused too, since it says the caller expected another size.
    DestinationLengthMismatch {
        expected_bytes: usize,
        actual_bytes: usize,
    },
}

impl fmt::Display for TrayIconError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::SizeOutOfRange { requested_pixels } => write!(
                formatter,
                "tray icon size {requested_pixels} pixels is outside \
                 {MINIMUM_TRAY_ICON_PIXELS} to {MAXIMUM_TRAY_ICON_PIXELS}"
            ),
            Self::ColourOutOfRange { packed_value } => write!(
                formatter,
                "packed colour {packed_value:#x} has bits set above its 24 bits of red, green and blue"
            ),
            Self::DestinationLengthMismatch {
                expected_bytes,
                actual_bytes,
            } => write!(
                formatter,
                "destination holds {actual_bytes} bytes; the tray icon needs exactly {expected_bytes}"
            ),
        }
    }
}

impl std::error::Error for TrayIconError {}
