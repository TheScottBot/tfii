//! Drawing one frame.

use crate::colour::PanelColour;
use crate::fonts::FontSet;
use crate::frame::{check_scale, icon_side_pixels};
use crate::glyph::{GlyphCache, GlyphImage, GlyphKey, SUBPIXEL_STEPS, draw_glyph};
use crate::layout::{LineMetrics, PanelLayout};
use crate::paint::{Canvas, PixelBox, to_float};
use crate::text::{ShapedLine, runs_right_to_left, shape_line, shape_line_to_fit, wrap_lines};
use crate::{
    DrawnPanelError, FrameSize, MAXIMUM_CACHED_GLYPH_BYTES, MAXIMUM_SCALE, PanelFonts, PanelFrame,
    PanelRow, PanelTheme, PixelRect,
};

/// What a frame drew and where, for the presenter's accessibility elements
/// and its input method's candidate window, with every shortfall counted.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FrameReport {
    pub size: FrameSize,
    /// The panel's edge, its outline's centre line.
    pub panel: PixelRect,
    pub query_field: PixelRect,
    /// Where the insertion point is drawn, after the query and any text
    /// being composed.
    pub caret: PixelRect,
    pub result_count: PixelRect,
    pub list: PixelRect,
    /// The geometry of a row of two lines at the list's top.
    pub two_line_row: RowGeometry,
    /// The geometry of a row of three lines, with its neighbours, at the
    /// list's top: one detail line taller.
    pub three_line_row: RowGeometry,
    /// How many slots the notices take at the list's top, before the rows,
    /// each as tall as a row of three lines.
    pub notice_slots: u32,
    /// The first row drawn and how many are drawn after it.
    pub first_visible_row: usize,
    pub visible_row_count: usize,
    /// Glyphs no font supplied had: each would be an empty box.
    pub missing_glyphs: u32,
    /// Glyphs a font had but that could not be drawn, such as a colour
    /// image that would not decode.
    pub undrawable_glyphs: u32,
    /// Fallback fonts that could not be read as fonts, or could not shape
    /// text they have the characters of, and were skipped.
    pub unreadable_fallback_fonts: u32,
    /// The notices needed more lines than the list holds, so the last line
    /// shown ends in an ellipsis.
    pub notices_cut: bool,
}

impl FrameReport {
    /// Where the row drawn `visible_index` places below the first is, `rows`
    /// being the frame's. Rows stand one under the other with nothing
    /// between them, each as tall as its own lines.
    #[must_use]
    pub fn row_geometry(&self, rows: &[PanelRow], visible_index: usize) -> RowGeometry {
        let kind_of = |row: &PanelRow| {
            if row.neighbours.is_empty() {
                self.two_line_row
            } else {
                self.three_line_row
            }
        };
        let shown = rows.get(self.first_visible_row..).unwrap_or_default();
        let above: f64 = shown
            .iter()
            .take(visible_index)
            .map(|row| kind_of(row).slot.height)
            .sum();
        let notices = f64::from(self.notice_slots) * self.three_line_row.slot.height;
        shown
            .get(visible_index)
            .map_or(self.two_line_row, kind_of)
            .moved_down(notices + above)
    }
}

/// Where a row's parts go, in the frame's pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RowGeometry {
    /// The whole row, the panel's width.
    pub slot: PixelRect,
    pub icon: PixelRect,
    /// Where the title and the detail line start.
    pub text_left: f64,
    pub baselines: RowBaselines,
    /// The selection fill, when the row is selected.
    pub selection: PixelRect,
}

/// Where the lines of a row stand.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RowBaselines {
    pub title: f64,
    pub detail: f64,
    /// One detail line step below the detail line; nothing is drawn there
    /// in a row without neighbours.
    pub neighbours: f64,
}

impl RowBaselines {
    fn moved_down(self, distance: f64) -> Self {
        Self {
            title: self.title + distance,
            detail: self.detail + distance,
            neighbours: self.neighbours + distance,
        }
    }
}

impl RowGeometry {
    fn moved_down(self, distance: f64) -> Self {
        Self {
            slot: self.slot.moved_down(distance),
            icon: self.icon.moved_down(distance),
            text_left: self.text_left,
            baselines: self.baselines.moved_down(distance),
            selection: self.selection.moved_down(distance),
        }
    }

    /// A row at the list's top. Its lines are centred in it as one block:
    /// the title's line, the gap to the detail line's baseline, and one
    /// detail line step more when it has neighbours. A row is that step
    /// taller too, so every row has the same room above and below its lines
    /// and every two rows the same gap between theirs. The icon is centred
    /// beside them.
    fn at_the_lists_top(
        theme: &PanelTheme,
        metrics: LineMetrics,
        layout: &PanelLayout,
        scale: f64,
        has_neighbours: bool,
    ) -> Self {
        let (height, neighbours_step) = if has_neighbours {
            (layout.three_line_row_height, layout.detail_line_step)
        } else {
            (layout.two_line_row_height, 0.0)
        };
        let slot = PixelRect {
            left: layout.list.left,
            top: layout.list.top,
            width: layout.list.width,
            height,
        };
        let icon_side = theme.icon_size * scale;
        let icon = PixelRect {
            left: layout.content_left,
            top: slot.top + (slot.height - icon_side) / 2.0,
            width: icon_side,
            height: icon_side,
        };
        let title_line = theme.title_font_size * metrics.line_height * scale;
        let baseline_gap = theme.title_to_context_baseline * scale;
        let block_top =
            slot.top + (slot.height - title_line - baseline_gap - neighbours_step) / 2.0;
        let title = block_top + theme.title_font_size * metrics.ascender * scale;
        let baselines = RowBaselines {
            title,
            detail: title + baseline_gap,
            neighbours: title + baseline_gap + layout.detail_line_step,
        };
        let last_baseline = baselines.detail + neighbours_step;
        let detail_descent =
            theme.detail_font_size * (metrics.line_height - metrics.ascender) * scale;
        let inset = theme.selection_inset * scale;
        let selection_top = (block_top.min(icon.top) - inset).max(slot.top);
        let selection_bottom =
            ((last_baseline + detail_descent).max(icon.bottom()) + inset).min(slot.bottom());
        let selection_left = icon.left - inset;
        Self {
            slot,
            icon,
            text_left: icon.left + (theme.icon_size + theme.icon_to_text) * scale,
            baselines,
            selection: PixelRect {
                left: selection_left,
                top: selection_top,
                width: layout.content_right + inset - selection_left,
                height: (selection_bottom - selection_top).max(0.0),
            },
        }
    }
}

/// A frame drawn into a buffer of its own.
#[derive(Clone, Debug)]
pub struct RenderedFrame {
    pub report: FrameReport,
    pub pixels: Vec<u8>,
}

/// The panel's background as last drawn: its glow, fill, outline and
/// divider, which change only with the theme and the scale.
#[derive(Debug)]
struct Background {
    theme: PanelTheme,
    scale_bits: u64,
    pixels: Vec<u8>,
}

/// Draws frames, keeping what is costly to draw again between them: the
/// panel's background with its glow, and glyph images. Everything it keeps
/// is released by [`PanelRenderer::release`], or by dropping it.
#[derive(Debug, Default)]
pub struct PanelRenderer {
    background: Option<Background>,
    glyphs: GlyphCache,
}

/// Checks the theme, the fonts and the scale, and reads the theme font's
/// line measures.
fn checked_layout(
    theme: &PanelTheme,
    fonts: &PanelFonts,
    scale: f64,
) -> Result<(LineMetrics, PanelLayout), DrawnPanelError> {
    theme.check()?;
    fonts.check()?;
    check_scale(scale)?;
    let face = crate::fonts::read_face(fonts.primary.font_bytes(), fonts.primary.face_index)
        .filter(|face| face.units_per_em() > 0)
        .ok_or(DrawnPanelError::PrimaryFontUnreadable)?;
    let metrics = LineMetrics::of(&face);
    Ok((metrics, PanelLayout::new(theme, metrics, scale)))
}

/// What drawing text needs beside the frame: the fonts and the glyphs.
struct TextPainter<'renderer, 'font> {
    fonts: FontSet<'font>,
    glyphs: &'renderer mut GlyphCache,
    undrawable: u32,
    missing: u32,
}

impl TextPainter<'_, '_> {
    /// Draws a shaped line with its start at `left` on a baseline, clipped.
    fn draw(
        &mut self,
        canvas: &mut Canvas,
        line: &ShapedLine,
        (left, baseline): (f64, f64),
        size_pixels: f64,
        colour: PanelColour,
        clip: PixelBox,
    ) {
        self.missing += line.missing;
        let baseline = baseline.round();
        for glyph in &line.glyphs {
            let pen_x = left + glyph.pen_x;
            let whole_x = pen_x.floor();
            let mut subpixel = ((pen_x - whole_x) * f64::from(SUBPIXEL_STEPS)).round();
            let mut whole_x = whole_x;
            if subpixel >= f64::from(SUBPIXEL_STEPS) {
                subpixel = 0.0;
                whole_x += 1.0;
            }
            let subpixel_step = u8::try_from(crate::frame::float_to_pixels(subpixel)).unwrap_or(0);
            let key = GlyphKey {
                font_index: glyph.font_index,
                glyph_id: glyph.glyph_id,
                size_bits: size_pixels.to_bits(),
                subpixel_step,
            };
            let Some(face) = self.fonts.face(glyph.font_index) else {
                continue;
            };
            let draws_images = crate::glyph::has_raster_images(face);
            let image = self.glyphs.image(key, || {
                draw_glyph(face, glyph.glyph_id, size_pixels, subpixel_step)
            });
            let origin_x = float_to_offset(whole_x);
            let origin_y = float_to_offset((baseline - glyph.rise).round());
            match image {
                // An image font's glyph with no image at any size and no
                // outline would be drawn blank where something is seen.
                GlyphImage::Empty if draws_images && glyph.shows_ink => self.undrawable += 1,
                GlyphImage::Empty => {}
                GlyphImage::Undrawable => self.undrawable += 1,
                GlyphImage::Mask {
                    left,
                    top,
                    width,
                    coverage,
                } => {
                    canvas.paint_mask(
                        coverage,
                        *width,
                        origin_x + left,
                        origin_y + top,
                        colour,
                        clip,
                    );
                }
                GlyphImage::Colour {
                    left,
                    top,
                    width,
                    pixels,
                } => {
                    canvas.paint_image(pixels, *width, origin_x + left, origin_y + top, 1.0, clip);
                }
            }
        }
    }
}

fn float_to_offset(value: f64) -> i64 {
    #[expect(
        clippy::cast_possible_truncation,
        reason = "positions within a bounded frame"
    )]
    let offset = value.clamp(-1.0e12, 1.0e12) as i64;
    offset
}

/// A filled triangle with an exclamation mark cut out of it: the warning
/// sign every notice carries, so a notice is never told by colour alone.
fn paint_warning_sign(canvas: &mut Canvas, place: PixelRect, sign: PanelColour, mark: PanelColour) {
    /// Each pixel is sampled at this many points across and down.
    const SAMPLES: usize = 4;
    let corners = [
        (
            place.left + place.width / 2.0,
            place.top + place.height * 0.06,
        ),
        (place.right(), place.bottom() - place.height * 0.1),
        (place.left, place.bottom() - place.height * 0.1),
    ];
    let inside_triangle = |point_x: f64, point_y: f64| {
        let side = |first: (f64, f64), second: (f64, f64)| {
            (second.0 - first.0) * (point_y - first.1) - (second.1 - first.1) * (point_x - first.0)
        };
        let signs = [
            side(corners[0], corners[1]),
            side(corners[1], corners[2]),
            side(corners[2], corners[0]),
        ];
        signs.iter().all(|value| *value >= 0.0) || signs.iter().all(|value| *value <= 0.0)
    };
    let stem_width = place.width * 0.12;
    let stem = PixelRect {
        left: place.left + (place.width - stem_width) / 2.0,
        top: place.top + place.height * 0.36,
        width: stem_width,
        height: place.height * 0.28,
    };
    let dot = PixelRect {
        top: place.top + place.height * 0.7,
        height: stem_width,
        ..stem
    };
    let area = PixelBox::covering(place, canvas);
    let sample_count = to_float(SAMPLES * SAMPLES);
    let mut sign_mask = Vec::with_capacity((area.right - area.left) * (area.bottom - area.top));
    let mut mark_mask = Vec::with_capacity(sign_mask.capacity());
    for row in area.top..area.bottom {
        for column in area.left..area.right {
            let mut in_sign = 0.0;
            let mut in_mark = 0.0;
            for sample in 0..SAMPLES * SAMPLES {
                let point_x =
                    to_float(column) + (to_float(sample % SAMPLES) + 0.5) / to_float(SAMPLES);
                let point_y =
                    to_float(row) + (to_float(sample / SAMPLES) + 0.5) / to_float(SAMPLES);
                if inside_triangle(point_x, point_y) {
                    in_sign += 1.0;
                    let within = |rect: PixelRect| {
                        point_x >= rect.left
                            && point_x < rect.right()
                            && point_y >= rect.top
                            && point_y < rect.bottom()
                    };
                    if within(stem) || within(dot) {
                        in_mark += 1.0;
                    }
                }
            }
            sign_mask.push(crate::paint::unit_to_byte(in_sign / sample_count * 255.0));
            mark_mask.push(crate::paint::unit_to_byte(in_mark / sample_count * 255.0));
        }
    }
    let left = i64::try_from(area.left).unwrap_or(0);
    let top = i64::try_from(area.top).unwrap_or(0);
    let width = area.right - area.left;
    let whole = canvas.whole();
    canvas.paint_mask(&sign_mask, width, left, top, sign, whole);
    canvas.paint_mask(&mark_mask, width, left, top, mark, whole);
}

fn whole_box(rect: PixelRect, canvas: &Canvas) -> PixelBox {
    PixelBox::covering(rect, canvas)
}

/// A clip from `left` to `right` across, and `top` to `bottom` down,
/// rounded outwards to whole pixels.
fn clip_between(canvas: &Canvas, (left, top): (f64, f64), (right, bottom): (f64, f64)) -> PixelBox {
    whole_box(
        PixelRect {
            left,
            top,
            width: (right - left).max(0.0),
            height: (bottom - top).max(0.0),
        },
        canvas,
    )
}

impl PanelRenderer {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The size of every frame drawn with this theme, fonts and scale.
    ///
    /// # Errors
    ///
    /// The theme, fonts or scale refused, as a [`DrawnPanelError`].
    pub fn frame_size(
        theme: &PanelTheme,
        fonts: &PanelFonts,
        scale: f64,
    ) -> Result<FrameSize, DrawnPanelError> {
        Ok(checked_layout(theme, fonts, scale)?.1.size)
    }

    /// The largest buffer any valid theme can need, at the largest scale:
    /// the memory bound of a frame.
    #[must_use]
    pub fn maximum_frame_bytes() -> usize {
        PanelLayout::new(&PanelTheme::largest(), LineMetrics::TALLEST, MAXIMUM_SCALE)
            .size
            .buffer_length()
    }

    /// What the renderer may hold between frames at most: the background,
    /// the size of the largest frame, and the glyph cache's bound.
    #[must_use]
    pub fn maximum_held_bytes() -> usize {
        Self::maximum_frame_bytes() + MAXIMUM_CACHED_GLYPH_BYTES
    }

    /// What drawing may use at most (WE14): the frame, what the renderer
    /// holds, and while a first frame's background is drawn, the glow's
    /// working memory.
    #[must_use]
    pub fn maximum_memory_bytes() -> usize {
        let largest = PanelTheme::largest();
        let size = PanelLayout::new(&largest, LineMetrics::TALLEST, MAXIMUM_SCALE).size;
        Self::maximum_frame_bytes()
            + Self::maximum_held_bytes()
            + crate::glow::working_bytes(&largest, MAXIMUM_SCALE, size)
    }

    /// Draws a frame into a buffer of its own.
    ///
    /// # Errors
    ///
    /// The first bound the theme, fonts or frame broke.
    pub fn render(
        &mut self,
        theme: &PanelTheme,
        fonts: &PanelFonts,
        frame: &PanelFrame,
    ) -> Result<RenderedFrame, DrawnPanelError> {
        let size = Self::frame_size(theme, fonts, frame.scale)?;
        let mut pixels = vec![0; size.buffer_length()];
        let report = self.render_into(theme, fonts, frame, &mut pixels)?;
        Ok(RenderedFrame { report, pixels })
    }

    /// Draws a frame into the caller's buffer, which must be exactly the
    /// frame's length. On any error nothing is written.
    ///
    /// # Errors
    ///
    /// The first bound the theme, fonts or frame broke, or
    /// [`DrawnPanelError::DestinationLengthMismatch`].
    pub fn render_into(
        &mut self,
        theme: &PanelTheme,
        fonts: &PanelFonts,
        frame: &PanelFrame,
        destination: &mut [u8],
    ) -> Result<FrameReport, DrawnPanelError> {
        theme.check()?;
        fonts.check()?;
        frame.check(theme)?;
        let (metrics, layout) = checked_layout(theme, fonts, frame.scale)?;
        let font_set = FontSet::new(fonts)?;
        let expected_bytes = layout.size.buffer_length();
        if destination.len() != expected_bytes {
            return Err(DrawnPanelError::DestinationLengthMismatch {
                expected_bytes,
                actual_bytes: destination.len(),
            });
        }
        self.paint_background(theme, frame.scale, &layout, destination);
        self.glyphs.use_fonts(font_set.identity());
        let mut painter = TextPainter {
            fonts: font_set,
            glyphs: &mut self.glyphs,
            undrawable: 0,
            missing: 0,
        };
        let mut canvas = Canvas {
            pixels: destination,
            width: usize::try_from(layout.size.width_pixels).unwrap_or(0),
            height: usize::try_from(layout.size.height_pixels).unwrap_or(0),
        };
        let mut report = FrameReport {
            size: layout.size,
            panel: layout.panel,
            list: layout.list,
            two_line_row: RowGeometry::at_the_lists_top(
                theme,
                metrics,
                &layout,
                frame.scale,
                false,
            ),
            three_line_row: RowGeometry::at_the_lists_top(
                theme,
                metrics,
                &layout,
                frame.scale,
                true,
            ),
            ..FrameReport::default()
        };
        paint_query_line(
            &mut canvas,
            &mut painter,
            theme,
            metrics,
            &layout,
            frame,
            &mut report,
        );
        paint_notices(
            &mut canvas,
            &mut painter,
            theme,
            metrics,
            &layout,
            frame,
            &mut report,
        );
        paint_rows(
            &mut canvas,
            &mut painter,
            theme,
            &layout,
            frame,
            &mut report,
        );
        report.missing_glyphs = painter.missing;
        report.undrawable_glyphs = painter.undrawable;
        report.unreadable_fallback_fonts = painter.fonts.unusable_fallbacks();
        Ok(report)
    }

    /// Copies the background into the frame, drawing it first when the
    /// theme or the scale changed.
    fn paint_background(
        &mut self,
        theme: &PanelTheme,
        scale: f64,
        layout: &PanelLayout,
        destination: &mut [u8],
    ) {
        let current = self.background.as_ref().is_some_and(|background| {
            background.theme == *theme
                && background.scale_bits == scale.to_bits()
                && background.pixels.len() == destination.len()
        });
        if !current {
            self.background = None;
            let mut pixels = vec![0; destination.len()];
            let mut canvas = Canvas {
                pixels: &mut pixels,
                width: usize::try_from(layout.size.width_pixels).unwrap_or(0),
                height: usize::try_from(layout.size.height_pixels).unwrap_or(0),
            };
            crate::glow::paint_glow(&mut canvas, theme, scale, layout.panel);
            let whole = canvas.whole();
            let corner_radius = theme.corner_radius * scale;
            canvas.fill_rounded_rect(layout.panel, corner_radius, theme.panel_fill, whole);
            let divider_clip = clip_between(
                &canvas,
                (layout.panel.left, layout.divider.top),
                (layout.panel.right(), layout.divider.bottom()),
            );
            canvas.fill_rounded_rect(layout.divider, 0.0, theme.divider_colour, divider_clip);
            canvas.stroke_rounded_rect(
                layout.panel,
                corner_radius,
                theme.outline_width * scale,
                theme.outline_colour,
            );
            self.background = Some(Background {
                theme: *theme,
                scale_bits: scale.to_bits(),
                pixels,
            });
        }
        if let Some(background) = &self.background {
            destination.copy_from_slice(&background.pixels);
        }
    }

    /// The bytes held between frames.
    #[must_use]
    pub fn held_bytes(&self) -> usize {
        self.background
            .as_ref()
            .map_or(0, |background| background.pixels.len())
            + self.glyphs.held_bytes()
    }

    /// Gives back everything held between frames, as when the panel is
    /// dismissed (section 13: buffers are kept only while shown).
    pub fn release(&mut self) {
        self.background = None;
        self.glyphs.release();
    }
}

/// The query, or the placeholder while nothing is typed, any text being
/// composed underlined after it, the insertion point, and the count.
fn paint_query_line(
    canvas: &mut Canvas,
    painter: &mut TextPainter,
    theme: &PanelTheme,
    metrics: LineMetrics,
    layout: &PanelLayout,
    frame: &PanelFrame,
    report: &mut FrameReport,
) {
    let scale = frame.scale;
    let detail_size = theme.detail_font_size * scale;
    let count_line = shape_line_to_fit(
        &mut painter.fonts,
        frame.result_count,
        detail_size,
        layout.query_line.width,
    )
    .0;
    let count_height = detail_size * metrics.line_height;
    let count_ascender = detail_size * metrics.ascender;
    report.result_count = PixelRect {
        left: layout.content_right - count_line.width,
        top: layout.query_baseline - count_ascender,
        width: count_line.width,
        height: count_height,
    };
    let count_clip = clip_between(
        canvas,
        (report.result_count.left, layout.panel.top),
        (layout.content_right + 1.0, layout.divider.top),
    );
    painter.draw(
        canvas,
        &count_line,
        (report.result_count.left, layout.query_baseline),
        detail_size,
        theme.dim_text,
        count_clip,
    );
    let field_right = if frame.result_count.is_empty() {
        layout.content_right
    } else {
        report.result_count.left - theme.padding_horizontal * scale
    };
    report.query_field = PixelRect {
        width: (field_right - layout.query_line.left).max(0.0),
        ..layout.query_line
    };
    report.caret = paint_query_field(canvas, painter, theme, layout, frame, report.query_field);
}

/// The query or the placeholder in the query field, and the insertion
/// point, whose place it returns.
fn paint_query_field(
    canvas: &mut Canvas,
    painter: &mut TextPainter,
    theme: &PanelTheme,
    layout: &PanelLayout,
    frame: &PanelFrame,
    field: PixelRect,
) -> PixelRect {
    let scale = frame.scale;
    let query_size = theme.query_font_size * scale;
    let field_clip = clip_between(
        canvas,
        (field.left, layout.panel.top),
        (field.right(), layout.divider.top),
    );
    let caret_width = (theme.divider_width * scale).max(1.0);
    let caret = if frame.query.is_empty()
        && frame.marked_text.is_empty()
        && frame.query_after_marked.is_empty()
    {
        let placeholder = shape_line_to_fit(
            &mut painter.fonts,
            frame.placeholder,
            query_size,
            field.width,
        )
        .0;
        painter.draw(
            canvas,
            &placeholder,
            (field.left, layout.query_baseline),
            query_size,
            theme.dim_text,
            field_clip,
        );
        PixelRect {
            left: field.left,
            top: field.top,
            width: caret_width,
            height: field.height,
        }
    } else {
        let query = shape_line(&mut painter.fonts, frame.query, query_size);
        let marked = shape_line(&mut painter.fonts, frame.marked_text, query_size);
        let after = shape_line(&mut painter.fonts, frame.query_after_marked, query_size);
        // The caret stands at the logical end of the marked text, which is
        // the end of what is typed unless a word within it is reconverted.
        // Left to right, that is the marked text's right: text wider than
        // the field is drawn shifted left, so the caret stays in view.
        // Right to left, it is the marked text's left, with the marked text
        // before the query and the text after it before that.
        let right_to_left = runs_right_to_left(
            frame.query,
            if frame.marked_text.is_empty() {
                frame.query_after_marked
            } else {
                frame.marked_text
            },
        );
        let shift = if right_to_left {
            0.0
        } else {
            (query.width + marked.width + caret_width - field.width).max(0.0)
        };
        let (query_left, marked_left, after_left) = if right_to_left {
            let after_left = field.left + caret_width;
            let marked_left = after_left + after.width;
            (marked_left + marked.width, marked_left, after_left)
        } else {
            let query_left = field.left - shift;
            let marked_left = query_left + query.width;
            (query_left, marked_left, marked_left + marked.width)
        };
        painter.draw(
            canvas,
            &query,
            (query_left, layout.query_baseline),
            query_size,
            theme.primary_text,
            field_clip,
        );
        for (part, part_left) in [(&marked, marked_left), (&after, after_left)] {
            painter.draw(
                canvas,
                part,
                (part_left, layout.query_baseline),
                query_size,
                theme.primary_text,
                field_clip,
            );
        }
        if !frame.marked_text.is_empty() {
            let underline = PixelRect {
                left: marked_left,
                top: layout.query_baseline.round() + caret_width,
                width: marked.width,
                height: caret_width,
            };
            canvas.fill_rounded_rect(underline, 0.0, theme.primary_text, field_clip);
        }
        let caret_left = if right_to_left {
            marked_left - caret_width
        } else {
            marked_left + marked.width
        };
        PixelRect {
            left: caret_left.min(field.right() - caret_width).max(field.left),
            top: field.top,
            width: caret_width,
            height: field.height,
        }
    };
    canvas.fill_rounded_rect(caret, 0.0, theme.primary_text, field_clip);
    caret
}

/// The notices, each with its warning sign, in slots at the list's top as
/// tall as a row of three lines, wrapped to the text's width; past the
/// list's slots the last line shown ends in an ellipsis and the cut is
/// reported, whether the cut falls within a notice or between two.
fn paint_notices(
    canvas: &mut Canvas,
    painter: &mut TextPainter,
    theme: &PanelTheme,
    metrics: LineMetrics,
    layout: &PanelLayout,
    frame: &PanelFrame,
    report: &mut FrameReport,
) {
    let scale = frame.scale;
    let size_pixels = theme.detail_font_size * scale;
    let line_pitch = size_pixels * metrics.line_height;
    let pitch_lines = (layout.three_line_row_height / line_pitch).floor().max(1.0);
    let lines_per_slot = usize::try_from(crate::frame::float_to_pixels(pitch_lines)).unwrap_or(1);
    let slot_count = usize::try_from(theme.visible_rows).unwrap_or(0);
    let geometry = report.three_line_row;
    let text_width = (layout.content_right - geometry.text_left).max(0.0);
    let mut used_slots = 0;
    for (notice_index, notice) in frame.notices.iter().enumerate() {
        let free_slots = slot_count.saturating_sub(used_slots);
        if free_slots == 0 {
            report.notices_cut = true;
            break;
        }
        let (mut lines, mut cut) = wrap_lines(
            &mut painter.fonts,
            notice,
            size_pixels,
            text_width,
            (free_slots * lines_per_slot, false),
        );
        let more_follow = notice_index + 1 < frame.notices.len();
        if !cut && more_follow && lines.len().div_ceil(lines_per_slot).max(1) >= free_slots {
            // This notice fills the list and the next is left out: its last
            // line ends in an ellipsis, so the cut shows.
            (lines, cut) = wrap_lines(
                &mut painter.fonts,
                notice,
                size_pixels,
                text_width,
                (lines.len().max(1), true),
            );
        }
        report.notices_cut |= cut;
        let slots = lines.len().div_ceil(lines_per_slot).max(1);
        let place = geometry.moved_down(to_float(used_slots) * layout.three_line_row_height);
        let block_height = to_float(slots) * layout.three_line_row_height;
        let text_height = to_float(lines.len()) * line_pitch;
        let first_baseline =
            place.slot.top + (block_height - text_height) / 2.0 + size_pixels * metrics.ascender;
        let icon = PixelRect {
            top: place.slot.top + (block_height - place.icon.height) / 2.0,
            ..place.icon
        };
        paint_warning_sign(canvas, icon, theme.primary_text, theme.panel_fill);
        let clip = clip_between(
            canvas,
            (geometry.text_left, place.slot.top),
            (layout.content_right, place.slot.top + block_height),
        );
        for (line_index, line) in lines.iter().enumerate() {
            let baseline = first_baseline + to_float(line_index) * line_pitch;
            painter.draw(
                canvas,
                line,
                (geometry.text_left, baseline),
                size_pixels,
                theme.primary_text,
                clip,
            );
        }
        used_slots += slots;
    }
    report.notice_slots = u32::try_from(used_slots).unwrap_or(u32::MAX);
}

/// The first row shown and how many are, in the room of this many slots.
/// Counted in design units, so the same rows show at every scale.
fn rows_shown(frame: &PanelFrame, layout: &PanelLayout, free_slots: usize) -> (usize, usize) {
    let two_lines = layout.two_line_row_height / frame.scale;
    let three_lines = layout.three_line_row_height / frame.scale;
    let row_heights: Vec<f64> = frame
        .rows
        .iter()
        .map(|row| {
            if row.neighbours.is_empty() {
                two_lines
            } else {
                three_lines
            }
        })
        .collect();
    crate::rows::whole_rows_shown(
        &row_heights,
        to_float(free_slots) * three_lines,
        frame.scroll_anchor_row,
        frame.selected_row,
    )
}

/// The whole rows that fit in the room the notices left, the selected one
/// filled.
fn paint_rows(
    canvas: &mut Canvas,
    painter: &mut TextPainter,
    theme: &PanelTheme,
    layout: &PanelLayout,
    frame: &PanelFrame,
    report: &mut FrameReport,
) {
    let scale = frame.scale;
    let slot_count = usize::try_from(theme.visible_rows).unwrap_or(0);
    let free_slots =
        slot_count.saturating_sub(usize::try_from(report.notice_slots).unwrap_or(usize::MAX));
    let (first, count) = rows_shown(frame, layout, free_slots);
    report.first_visible_row = first;
    report.visible_row_count = count;
    let title_size = theme.title_font_size * scale;
    let detail_size = theme.detail_font_size * scale;
    let side_pixels = icon_side_pixels(theme, scale);
    let icon_side = usize::try_from(side_pixels).unwrap_or(0);
    for visible_index in 0..count {
        let row_index = first + visible_index;
        let Some(row) = frame.rows.get(row_index) else {
            break;
        };
        let geometry = report.row_geometry(frame.rows, visible_index);
        let selected = frame.selected_row == Some(row_index);
        let slot_clip = whole_box(geometry.slot, canvas);
        if selected {
            canvas.fill_rounded_rect(
                geometry.selection,
                theme.selection_corner_radius * scale,
                theme.selection_fill,
                slot_clip,
            );
        }
        if let Some(icon) = row.icon {
            let left = float_to_offset(
                (geometry.icon.left + (geometry.icon.width - to_float(icon_side)) / 2.0).round(),
            );
            let top = float_to_offset(
                (geometry.icon.top + (geometry.icon.height - to_float(icon_side)) / 2.0).round(),
            );
            canvas.paint_image(
                icon.premultiplied_bgra,
                icon_side,
                left,
                top,
                1.0,
                slot_clip,
            );
        }
        let text_width = (layout.content_right - geometry.text_left).max(0.0);
        let text_clip = clip_between(
            canvas,
            (geometry.text_left, geometry.slot.top),
            (layout.content_right, geometry.slot.bottom()),
        );
        let (title_colour, detail_colour) = if selected {
            (theme.selection_text, theme.selection_text)
        } else if row.unavailable {
            (theme.primary_text, theme.dim_text)
        } else {
            (theme.primary_text, theme.secondary_text)
        };
        for (text, baseline, size_pixels, colour) in [
            (
                row.title,
                geometry.baselines.title,
                title_size,
                title_colour,
            ),
            (
                row.detail,
                geometry.baselines.detail,
                detail_size,
                detail_colour,
            ),
            (
                row.neighbours,
                geometry.baselines.neighbours,
                detail_size,
                detail_colour,
            ),
        ] {
            let line = shape_line_to_fit(&mut painter.fonts, text, size_pixels, text_width).0;
            painter.draw(
                canvas,
                &line,
                (geometry.text_left, baseline),
                size_pixels,
                colour,
                text_clip,
            );
        }
    }
}
