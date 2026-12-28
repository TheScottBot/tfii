//! Every bound the renderer checks its input against (datum 0.10), in one
//! place (datum 0.7). Text bounds are in UTF-8 bytes: four for each Unicode
//! scalar the protocol allows, so anything the daemon may send fits.

/// Four bytes a pixel: blue, green, red and alpha, premultiplied.
pub const BYTES_PER_PIXEL: usize = 4;

/// The display scales drawn: 100% to 300%. macOS draws at 1 and 2; Windows
/// also uses fractional scales (WE15). Beyond 3 a frame of the largest valid
/// theme would pass 412 MB, so larger scales are refused.
pub const MINIMUM_SCALE: f64 = 1.0;
pub const MAXIMUM_SCALE: f64 = 3.0;

/// The query: the protocol's `Query` is at most 512 scalars.
pub const MAXIMUM_QUERY_BYTES: usize = 2048;
/// Text an input method is composing, shown at the end of the query: no
/// longer than the query itself may be.
pub const MAXIMUM_MARKED_TEXT_BYTES: usize = 2048;
/// The query field's placeholder, a fixed string of the panel's own.
pub const MAXIMUM_PLACEHOLDER_BYTES: usize = 256;
/// The result count, such as "200 results".
pub const MAXIMUM_RESULT_COUNT_BYTES: usize = 64;
/// A result's title: the protocol's `Title` is at most 1,024 scalars.
pub const MAXIMUM_TITLE_BYTES: usize = 4096;
/// A result's detail line: its kind label, application name, context line
/// (at most 512 scalars) and any reason it cannot be focused, joined. The
/// neighbours' line under it, a part of the context line, has the same bound.
pub const MAXIMUM_DETAIL_BYTES: usize = 4096;
/// Results: the protocol's `SearchLimit` is at most 200.
pub const MAXIMUM_ROWS: usize = 200;
/// Notices shown at once: a failure and the standing problems.
pub const MAXIMUM_NOTICES: usize = 32;
pub const MAXIMUM_NOTICE_BYTES: usize = 4096;
/// Fallback fonts: macOS's cascade list for a font holds a few dozen.
pub const MAXIMUM_FALLBACK_FONTS: usize = 64;

/// Glyph images kept between frames. When a frame would pass it, the cache
/// is emptied and refilled, so memory stays bounded whatever is typed.
pub const MAXIMUM_CACHED_GLYPH_BYTES: usize = 16 * 1024 * 1024;

/// A glyph image is refused, and counted as undrawable, when it would be
/// larger than this many pixels on either side: four times the largest
/// font size at the largest scale, more than any real glyph needs.
pub(crate) const MAXIMUM_GLYPH_SIDE_PIXELS: u32 = 4 * 72 * 3;

/// A colour emoji font's embedded image is decoded only when its header
/// says it is at most this many pixels on each side; `Apple Color Emoji`'s
/// largest strike is 160.
pub(crate) const MAXIMUM_EMBEDDED_IMAGE_SIDE_PIXELS: u32 = 512;

/// An outline is refused, and its glyph counted as undrawable, past this many
/// lines once its curves are flattened.
pub(crate) const MAXIMUM_OUTLINE_LINES: usize = 1 << 16;

/// The work done in one frame, over all its fonts, to tell which glyphs can
/// be seen, in points of outlines gone through: more than a frame full of
/// different Chinese characters takes. Past it glyphs are taken as seen until
/// they are drawn.
pub(crate) const MAXIMUM_INK_WORK: usize = 1 << 22;

/// What each glyph asked about counts for besides its points, since an
/// outline can take work and have none: `harfrust` lets one take about a
/// millisecond. So at most 1,024 glyphs are asked about in a frame, for which
/// fonts made to be slow take about a second.
pub(crate) const INK_WORK_OF_A_GLYPH: usize = 1 << 12;
