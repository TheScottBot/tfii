//! An opaque theme colour (shared/theme/README.md, Values: colours have no
//! alpha).

use crate::DrawnPanelError;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PanelColour {
    pub red: u8,
    pub green: u8,
    pub blue: u8,
}

impl PanelColour {
    #[must_use]
    pub const fn new(red: u8, green: u8, blue: u8) -> Self {
        Self { red, green, blue }
    }

    /// A colour packed as `0xRRGGBB`, the form the C ABI passes.
    ///
    /// # Errors
    ///
    /// [`DrawnPanelError::ColourOutOfRange`] when any bit above the 24 is set,
    /// naming the token, rather than reading the low bits alone.
    pub fn from_packed_rgb(packed: u32, token: &'static str) -> Result<Self, DrawnPanelError> {
        if packed > 0x00ff_ffff {
            return Err(DrawnPanelError::ColourOutOfRange { token });
        }
        let [_, red, green, blue] = packed.to_be_bytes();
        Ok(Self::new(red, green, blue))
    }
}
