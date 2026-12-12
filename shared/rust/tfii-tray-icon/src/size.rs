use crate::TrayIconError;

/// Below 8 pixels nothing of the design survives, and 256 is the largest icon
/// Windows uses anywhere; the same bounds as Thyme's tray icon.
pub const MINIMUM_TRAY_ICON_PIXELS: u32 = 8;
pub const MAXIMUM_TRAY_ICON_PIXELS: u32 = 256;

/// Blue, green, red and alpha, one byte each.
pub const BYTES_PER_PIXEL: usize = 4;

/// A tray icon's width and height in pixels, known to lie within the bounds.
/// The icon is always square.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TrayIconSize {
    /// Held as `u16` because 256 fits, so every conversion from it to an
    /// index or a coordinate is lossless.
    pixels: u16,
}

impl TrayIconSize {
    /// Accepts a size within the bounds.
    ///
    /// # Errors
    ///
    /// [`TrayIconError::SizeOutOfRange`] for a size outside the bounds; it is
    /// never clamped, because a caller asking for 300 pixels has made a
    /// mistake an icon of 256 would hide.
    pub fn new(pixels: u32) -> Result<Self, TrayIconError> {
        let refusal = TrayIconError::SizeOutOfRange {
            requested_pixels: pixels,
        };
        if !(MINIMUM_TRAY_ICON_PIXELS..=MAXIMUM_TRAY_ICON_PIXELS).contains(&pixels) {
            return Err(refusal);
        }
        let pixels = u16::try_from(pixels).map_err(|_| refusal)?;
        Ok(Self { pixels })
    }

    #[must_use]
    pub fn pixels(self) -> u32 {
        u32::from(self.pixels)
    }

    /// The pixels along one side, for coordinates.
    pub(crate) fn side_pixels(self) -> u16 {
        self.pixels
    }

    /// The pixels along one side, for indexing.
    fn side_length(self) -> usize {
        usize::from(self.pixels)
    }

    /// The exact length in bytes of a buffer holding the icon.
    #[must_use]
    pub fn buffer_length(self) -> usize {
        self.side_length() * self.side_length() * BYTES_PER_PIXEL
    }
}
