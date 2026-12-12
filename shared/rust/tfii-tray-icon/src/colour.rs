use crate::{TrayIconError, TrayIconState};

/// The muted icon keeps this share of each colour's distance from the panel
/// fill, channel by channel: three eighths, close to the share Punchline's
/// inactive icon keeps of Thyme's violet. Derived rather than fixed, so a
/// user theme mutes towards its own tile. The template mask is muted by the
/// same share of its opacity.
///
/// Where a theme's colour is lighter than its tile in some channels and
/// darker in others, moving every channel by the same share can raise the
/// contrast against the tile. Muting must never make the icon stand out
/// more, so the share is then reduced a whole eighth at a time, to two
/// eighths, one and finally none, until the muted colour's WCAG contrast
/// with the tile is strictly below the active colour's. The one step rule
/// holds at every share, so at none each channel that differs from the
/// tile's sits one step from it. If even that does not lower the contrast,
/// which needs a colour almost exactly as luminous as its tile, the colour
/// is kept as it is: any change would raise the contrast, and the menu's
/// status line and the icon's description still say the icon is muted.
pub const MUTED_SHARE_NUMERATOR: u8 = 3;
pub const MUTED_SHARE_DENOMINATOR: u8 = 8;

/// An opaque sRGB colour, as the theme format defines colours: no alpha.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ThemeColour {
    pub red: u8,
    pub green: u8,
    pub blue: u8,
}

impl ThemeColour {
    #[must_use]
    pub const fn new(red: u8, green: u8, blue: u8) -> Self {
        Self { red, green, blue }
    }

    /// Reads `0xRRGGBB`, the form a `#rrggbb` theme colour takes as a number.
    ///
    /// # Errors
    ///
    /// [`TrayIconError::ColourOutOfRange`] when any bit above the low 24 is
    /// set, rather than ignoring those bits.
    pub fn from_packed_rgb(packed_value: u32) -> Result<Self, TrayIconError> {
        let [high, red, green, blue] = packed_value.to_be_bytes();
        if high != 0 {
            return Err(TrayIconError::ColourOutOfRange { packed_value });
        }
        Ok(Self::new(red, green, blue))
    }

    /// This colour muted against `tile`, by the rule on
    /// [`MUTED_SHARE_NUMERATOR`].
    fn muted_against(self, tile: Self) -> Self {
        let active_contrast = contrast_with(self, tile);
        (0..=MUTED_SHARE_NUMERATOR)
            .rev()
            .map(|share_numerator| {
                Self::new(
                    muted_channel(self.red, tile.red, share_numerator),
                    muted_channel(self.green, tile.green, share_numerator),
                    muted_channel(self.blue, tile.blue, share_numerator),
                )
            })
            .find(|candidate| contrast_with(*candidate, tile) < active_contrast)
            .unwrap_or(self)
    }

    /// WCAG 2.x relative luminance, from 0 for black to 1 for white.
    fn relative_luminance(self) -> f64 {
        let linear = |encoded: u8| {
            let fraction = f64::from(encoded) / 255.0;
            if fraction <= 0.040_45 {
                fraction / 12.92
            } else {
                ((fraction + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * linear(self.red) + 0.7152 * linear(self.green) + 0.0722 * linear(self.blue)
    }
}

/// WCAG 2.x contrast ratio between two colours, from 1 to 21.
fn contrast_with(first: ThemeColour, second: ThemeColour) -> f64 {
    let first_luminance = first.relative_luminance() + 0.05;
    let second_luminance = second.relative_luminance() + 0.05;
    first_luminance.max(second_luminance) / first_luminance.min(second_luminance)
}

/// One channel kept at `share_numerator` eighths of its distance from the
/// tile's, rounded half away from zero. A channel that differs from the tile's by so
/// little that the share rounds to nothing keeps one step instead, so a
/// colour distinct from the tile stays distinct once muted and the muted
/// interrobang never vanishes into its tile.
fn muted_channel(active: u8, tile: u8, share_numerator: u8) -> u8 {
    let distance = i16::from(active) - i16::from(tile);
    let scaled = distance * i16::from(share_numerator);
    let half_denominator = i16::from(MUTED_SHARE_DENOMINATOR / 2);
    let rounding = if scaled < 0 {
        -half_denominator
    } else {
        half_denominator
    };
    let mut kept = (scaled + rounding) / i16::from(MUTED_SHARE_DENOMINATOR);
    if kept == 0 && distance != 0 {
        kept = distance.signum();
    }
    // The kept distance has the sign of `distance` and no greater size, so
    // the result lies between `tile` and `active` and always fits.
    u8::try_from(i16::from(tile) + kept).unwrap_or(active)
}

/// The three theme tokens the icon is drawn from (section 13): the tile is
/// filled with `panel_fill` and edged with `outline_colour`, and the
/// interrobang is drawn in `primary_text`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TrayIconColours {
    pub panel_fill: ThemeColour,
    pub outline_colour: ThemeColour,
    pub primary_text: ThemeColour,
}

impl TrayIconColours {
    /// The colours the icon is drawn in for `state`. Muted keeps the tile and
    /// moves the outline and the interrobang towards it.
    #[must_use]
    pub fn for_state(self, state: TrayIconState) -> Self {
        match state {
            TrayIconState::Active => self,
            TrayIconState::Muted => Self {
                panel_fill: self.panel_fill,
                outline_colour: self.outline_colour.muted_against(self.panel_fill),
                primary_text: self.primary_text.muted_against(self.panel_fill),
            },
        }
    }
}
