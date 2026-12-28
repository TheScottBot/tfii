//! The drawn panel's renderer (specification section 13, WD21): one frame of
//! the search panel laid out from the panel's state and theme, and drawn into
//! a premultiplied BGRA buffer, as the author's Thyme clock draws itself.
//!
//! The crate is pure: no platform code, no file or system access, and no
//! `unsafe`. The platform supplies everything it cannot know itself: the
//! theme with every `system` token resolved, the bytes of the theme's font
//! and of the system's fallback fonts, the scale, and each row's icon as
//! pixels. So whole frames are compared with golden images on any host.
//!
//! Every input is checked against a bound before it is used, and refused
//! rather than cut short (datum 0.10). Within the bounds the renderer is
//! total: any panel state and any valid theme draws, in bounded time and
//! memory. What could not be drawn as asked, such as a character no font
//! supplied has, is counted in the frame's report rather than hidden.
#![forbid(unsafe_code)]

mod bounds;
mod characters;
mod colour;
mod error;
mod fonts;
mod frame;
mod glow;
mod glyph;
mod image_records;
mod layout;
mod paint;
mod render;
mod rows;
mod text;
mod theme;

pub use bounds::{
    BYTES_PER_PIXEL, MAXIMUM_CACHED_GLYPH_BYTES, MAXIMUM_DETAIL_BYTES, MAXIMUM_FALLBACK_FONTS,
    MAXIMUM_MARKED_TEXT_BYTES, MAXIMUM_NOTICE_BYTES, MAXIMUM_NOTICES, MAXIMUM_PLACEHOLDER_BYTES,
    MAXIMUM_QUERY_BYTES, MAXIMUM_RESULT_COUNT_BYTES, MAXIMUM_ROWS, MAXIMUM_SCALE,
    MAXIMUM_TITLE_BYTES, MINIMUM_SCALE,
};
pub use colour::PanelColour;
pub use error::{DrawnPanelError, TextField};
pub use fonts::{FontBytes, FontSource, PanelFonts, face_index_for_postscript_name};
pub use frame::{PanelFrame, PanelRow, RowIcon};
pub use layout::{FrameSize, PixelRect};
pub use render::{FrameReport, PanelRenderer, RenderedFrame, RowBaselines, RowGeometry};
pub use text::visual_cluster_order;
pub use theme::{NUMERIC_TOKEN_BOUNDS, PanelTheme, TokenBound};
