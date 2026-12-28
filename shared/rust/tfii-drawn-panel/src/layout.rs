//! Where everything goes, from the theme's layout tokens alone (section 13:
//! no size is written in the renderer), scaled to pixels.

use harfrust::font::Font;

use crate::PanelTheme;

/// A frame's size in pixels: the panel and the clear margin around it that
/// the glow falls into.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FrameSize {
    pub width_pixels: u32,
    pub height_pixels: u32,
}

impl FrameSize {
    /// The length in bytes of a buffer holding the frame.
    #[must_use]
    pub fn buffer_length(self) -> usize {
        let pixels = u64::from(self.width_pixels) * u64::from(self.height_pixels);
        usize::try_from(pixels).map_or(usize::MAX, |pixels| {
            pixels.saturating_mul(crate::BYTES_PER_PIXEL)
        })
    }
}

/// A rectangle in the frame's pixels, top left origin, y downwards.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PixelRect {
    pub left: f64,
    pub top: f64,
    pub width: f64,
    pub height: f64,
}

impl PixelRect {
    pub(crate) fn right(self) -> f64 {
        self.left + self.width
    }

    pub(crate) fn bottom(self) -> f64 {
        self.top + self.height
    }

    pub(crate) fn moved_down(self, distance: f64) -> Self {
        Self {
            top: self.top + distance,
            ..self
        }
    }
}

/// A font's vertical measures per unit of font size: how far it rises above
/// the baseline, and its line's height, ascender to descender, held between
/// one and two of its size so a font with odd metrics cannot break the
/// layout.
#[derive(Clone, Copy, Debug)]
pub(crate) struct LineMetrics {
    pub(crate) ascender: f64,
    pub(crate) line_height: f64,
}

/// How far past a whole unit a line may be and still not be rounded up. The
/// platform's own metrics for a font can be a hair above the font file's, and
/// `PanelStyleSheet` has the same tolerance, so a line of a whole number of
/// units is as tall in both presentations.
const LINE_ROUNDING_TOLERANCE: f64 = 0.01;

impl LineMetrics {
    pub(crate) fn of(font: &Font) -> Self {
        let units_per_em = f64::from(font.units_per_em());
        let line = font.metrics().h_line().unwrap_or_default();
        let ascender = line.ascender.to_f64() / units_per_em;
        let descender = line.descender.to_f64() / units_per_em;
        let line_height = (ascender - descender).clamp(1.0, 2.0);
        Self {
            ascender: ascender.clamp(0.0, line_height),
            line_height,
        }
    }

    /// How far a row's neighbour line stands below its detail line, and so
    /// what it adds to a row of `row_pitch`, in design units: one line of
    /// the detail font, rounded up to a whole unit as the native panel's
    /// labels are, so both presentations' rows are the same height.
    pub(crate) fn detail_line_step(self, theme: &PanelTheme) -> f64 {
        (theme.detail_font_size * self.line_height - LINE_ROUNDING_TOLERANCE).ceil()
    }

    /// The largest line any font may have, for the bound on a frame's size.
    pub(crate) const TALLEST: Self = Self {
        ascender: 2.0,
        line_height: 2.0,
    };
}

/// Where everything that does not depend on the frame's text goes.
#[derive(Clone, Copy, Debug)]
pub(crate) struct PanelLayout {
    pub(crate) size: FrameSize,
    pub(crate) panel: PixelRect,
    pub(crate) query_line: PixelRect,
    pub(crate) query_baseline: f64,
    pub(crate) divider: PixelRect,
    pub(crate) list: PixelRect,
    /// A row with a title and a detail line: the theme's `row_pitch`.
    pub(crate) two_line_row_height: f64,
    /// A row with its neighbours too, one detail line step taller. The list
    /// is `visible_rows` of these high.
    pub(crate) three_line_row_height: f64,
    pub(crate) detail_line_step: f64,
    /// Where text and icons end on the right.
    pub(crate) content_right: f64,
    pub(crate) content_left: f64,
}

impl PanelLayout {
    /// Lays out the panel from the theme's tokens alone
    /// (shared/theme/README.md, Layout).
    pub(crate) fn new(theme: &PanelTheme, metrics: LineMetrics, scale: f64) -> Self {
        let glow_reach = f64::from(crate::glow::reach_pixels(theme, scale));
        let outline_half = (theme.outline_width * scale / 2.0).ceil();
        let margin = glow_reach.max(outline_half) + 1.0;
        let detail_line_step = metrics.detail_line_step(theme);
        let three_line_row_height = theme.row_pitch + detail_line_step;
        let query_line_height = theme.query_font_size * metrics.line_height * scale;
        let panel_height = (theme.padding_vertical * 2.0
            + theme.query_font_size * metrics.line_height
            + theme.query_to_divider
            + theme.divider_width
            + theme.divider_to_list
            + f64::from(theme.visible_rows) * three_line_row_height)
            * scale;
        let panel = PixelRect {
            left: margin,
            top: margin,
            width: theme.panel_width * scale,
            height: panel_height,
        };
        let query_line = PixelRect {
            left: margin + theme.padding_horizontal * scale,
            top: margin + theme.padding_vertical * scale,
            width: (theme.panel_width - 2.0 * theme.padding_horizontal).max(0.0) * scale,
            height: query_line_height,
        };
        let divider = PixelRect {
            left: panel.left,
            top: query_line.bottom() + theme.query_to_divider * scale,
            width: panel.width,
            height: theme.divider_width * scale,
        };
        let list = PixelRect {
            left: panel.left,
            top: divider.bottom() + theme.divider_to_list * scale,
            width: panel.width,
            height: f64::from(theme.visible_rows) * three_line_row_height * scale,
        };
        let size = FrameSize {
            width_pixels: crate::frame::float_to_pixels(panel.width.ceil() + 2.0 * margin),
            height_pixels: crate::frame::float_to_pixels(panel.height.ceil() + 2.0 * margin),
        };
        Self {
            size,
            panel,
            query_line,
            query_baseline: query_line.top + theme.query_font_size * metrics.ascender * scale,
            divider,
            list,
            two_line_row_height: theme.row_pitch * scale,
            three_line_row_height: three_line_row_height * scale,
            detail_line_step: detail_line_step * scale,
            content_left: query_line.left,
            content_right: margin + (theme.panel_width - theme.padding_horizontal) * scale,
        }
    }
}
