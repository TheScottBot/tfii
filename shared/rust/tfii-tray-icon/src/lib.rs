//! The tfii tray icon (specification section 13, Tray icon): an interrobang on
//! a rounded square tile, drawn from the theme into a pixel buffer at the size
//! the system asks for, so no icon file is shipped.
#![forbid(unsafe_code)]

mod colour;
mod error;
mod geometry;
mod raster;
mod size;

pub use colour::{MUTED_SHARE_DENOMINATOR, MUTED_SHARE_NUMERATOR, ThemeColour, TrayIconColours};
pub use error::TrayIconError;
pub use geometry::InterrobangGeometry;
pub use raster::{
    TrayIconImage, render_template_mask, render_template_mask_into, render_tray_icon,
    render_tray_icon_into,
};
pub use size::{BYTES_PER_PIXEL, MAXIMUM_TRAY_ICON_PIXELS, MINIMUM_TRAY_ICON_PIXELS, TrayIconSize};

/// Whether the icon is drawn in the theme's colours or muted.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TrayIconState {
    /// The daemon is reachable and every provider is healthy.
    Active,
    /// The daemon cannot be reached, or a provider reports itself degraded.
    Muted,
}
