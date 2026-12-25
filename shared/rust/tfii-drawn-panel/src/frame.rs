//! What one frame shows: the panel's state as the view model holds it, with
//! the text the presenter composes from it (section 13, WD21). The renderer
//! decides nothing about meaning: titles, detail lines, the count and the
//! notices arrive as text, in the order the daemon and the view model gave.

use crate::bounds::{
    MAXIMUM_DETAIL_BYTES, MAXIMUM_MARKED_TEXT_BYTES, MAXIMUM_NOTICE_BYTES, MAXIMUM_NOTICES,
    MAXIMUM_PLACEHOLDER_BYTES, MAXIMUM_QUERY_BYTES, MAXIMUM_RESULT_COUNT_BYTES, MAXIMUM_ROWS,
    MAXIMUM_SCALE, MAXIMUM_TITLE_BYTES, MINIMUM_SCALE,
};
use crate::{BYTES_PER_PIXEL, DrawnPanelError, PanelTheme, TextField};

#[derive(Clone, Copy, Debug)]
pub struct PanelFrame<'text> {
    /// The query as typed and committed.
    pub query: &'text str,
    /// Text an input method is composing, drawn underlined after the query
    /// and not yet part of it (`NSTextInputClient` marked text).
    pub marked_text: &'text str,
    /// The typed text after the marked text, when an input method reconverts
    /// a word within the query rather than at its end: drawn after the
    /// marked text, not underlined. The caret stands at the end of the
    /// marked text. Within the query's bound together with `query`.
    pub query_after_marked: &'text str,
    /// Drawn in the query's place, dimmed, while both are empty.
    pub placeholder: &'text str,
    /// The result count, drawn on the query line, as the view model words it.
    pub result_count: &'text str,
    pub rows: &'text [PanelRow<'text>],
    pub selected_row: Option<usize>,
    /// The first row shown in the previous frame, so the list scrolls only as
    /// far as it must to keep the selection in view.
    pub scroll_anchor_row: usize,
    /// A failure, then the standing problems, each drawn with a warning
    /// sign so a notice is never told by colour alone (datum 0.16).
    pub notices: &'text [&'text str],
    /// Pixels per design unit: 1 at 100%, 2 at 200%.
    pub scale: f64,
}

#[derive(Clone, Copy, Debug)]
pub struct PanelRow<'text> {
    pub title: &'text str,
    /// The context line without its neighbours, and any reason the Thing
    /// cannot be focused, joined.
    pub detail: &'text str,
    /// The titles of the Thing's neighbours, such as those of the browser
    /// tabs either side of a tab, drawn under the detail line in its font
    /// and colour. Empty for a Thing without any, whose row has two lines.
    pub neighbours: &'text str,
    /// The provider says the Thing cannot be focused: the detail line is
    /// dimmed, and says why in its words, and so is the neighbours' line.
    pub unavailable: bool,
    pub icon: Option<RowIcon<'text>>,
}

/// A row's icon as the platform drew it, at the theme's icon size times the
/// scale, rounded, in the frame's own pixel layout.
#[derive(Clone, Copy, Debug)]
pub struct RowIcon<'pixels> {
    pub side_pixels: u32,
    pub premultiplied_bgra: &'pixels [u8],
}

fn check_text(text: &str, field: TextField, maximum_bytes: usize) -> Result<(), DrawnPanelError> {
    if text.len() > maximum_bytes {
        return Err(DrawnPanelError::TextTooLong {
            field,
            maximum_bytes,
        });
    }
    Ok(())
}

/// The side of a row's icon in pixels at a scale.
pub(crate) fn icon_side_pixels(theme: &PanelTheme, scale: f64) -> u32 {
    // The theme's bounds keep this between 8 and 192.
    float_to_pixels((theme.icon_size * scale).round())
}

/// A whole, non-negative pixel count from a value the bounds already keep
/// small; anything else is 0, which no caller relies on.
pub(crate) fn float_to_pixels(value: f64) -> u32 {
    if value.is_finite() && value >= 0.0 && value <= f64::from(u32::MAX) {
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "checked finite, non-negative and within u32 just above"
        )]
        let pixels = value as u32;
        pixels
    } else {
        0
    }
}

pub(crate) fn check_scale(scale: f64) -> Result<(), DrawnPanelError> {
    if scale.is_finite() && (MINIMUM_SCALE..=MAXIMUM_SCALE).contains(&scale) {
        Ok(())
    } else {
        Err(DrawnPanelError::ScaleOutOfRange)
    }
}

impl PanelFrame<'_> {
    /// Checks every bound, in a fixed order, before anything is drawn.
    ///
    /// # Errors
    ///
    /// The first bound broken, as a [`DrawnPanelError`].
    pub fn check(&self, theme: &PanelTheme) -> Result<(), DrawnPanelError> {
        check_scale(self.scale)?;
        check_text(self.query, TextField::Query, MAXIMUM_QUERY_BYTES)?;
        check_text(
            self.query_after_marked,
            TextField::QueryAfterMarked,
            MAXIMUM_QUERY_BYTES.saturating_sub(self.query.len()),
        )?;
        check_text(
            self.marked_text,
            TextField::MarkedText,
            MAXIMUM_MARKED_TEXT_BYTES,
        )?;
        check_text(
            self.placeholder,
            TextField::Placeholder,
            MAXIMUM_PLACEHOLDER_BYTES,
        )?;
        check_text(
            self.result_count,
            TextField::ResultCount,
            MAXIMUM_RESULT_COUNT_BYTES,
        )?;
        if self.rows.len() > MAXIMUM_ROWS {
            return Err(DrawnPanelError::TooManyRows {
                maximum: MAXIMUM_ROWS,
            });
        }
        let expected_side_pixels = icon_side_pixels(theme, self.scale);
        let expected_icon_bytes = usize::try_from(expected_side_pixels)
            .unwrap_or(usize::MAX)
            .saturating_mul(usize::try_from(expected_side_pixels).unwrap_or(usize::MAX))
            .saturating_mul(BYTES_PER_PIXEL);
        for (row_index, row) in self.rows.iter().enumerate() {
            check_text(
                row.title,
                TextField::Title { row: row_index },
                MAXIMUM_TITLE_BYTES,
            )?;
            check_text(
                row.detail,
                TextField::Detail { row: row_index },
                MAXIMUM_DETAIL_BYTES,
            )?;
            check_text(
                row.neighbours,
                TextField::Neighbours { row: row_index },
                MAXIMUM_DETAIL_BYTES,
            )?;
            if let Some(icon) = row.icon
                && (icon.side_pixels != expected_side_pixels
                    || icon.premultiplied_bgra.len() != expected_icon_bytes)
            {
                return Err(DrawnPanelError::IconSizeMismatch {
                    row: row_index,
                    expected_side_pixels,
                });
            }
        }
        if self
            .selected_row
            .is_some_and(|selected_row| selected_row >= self.rows.len())
        {
            return Err(DrawnPanelError::SelectedRowOutOfRange);
        }
        if self.notices.len() > MAXIMUM_NOTICES {
            return Err(DrawnPanelError::TooManyNotices {
                maximum: MAXIMUM_NOTICES,
            });
        }
        for (notice_index, notice) in self.notices.iter().enumerate() {
            check_text(
                notice,
                TextField::Notice {
                    index: notice_index,
                },
                MAXIMUM_NOTICE_BYTES,
            )?;
        }
        Ok(())
    }
}
