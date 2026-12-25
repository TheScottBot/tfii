//! Why a frame was refused. Every refusal names what broke its bound, never
//! a value from the input, since text may be a window title (datum 0.15).

use std::fmt;

/// Which piece of the frame's text broke its bound.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextField {
    Query,
    MarkedText,
    /// The typed text after the marked text, bounded with the query.
    QueryAfterMarked,
    Placeholder,
    ResultCount,
    Title {
        row: usize,
    },
    Detail {
        row: usize,
    },
    Neighbours {
        row: usize,
    },
    Notice {
        index: usize,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DrawnPanelError {
    /// A size or count in the theme lies outside the theme format's bounds
    /// (shared/theme/tfii-theme.schema.json), or is not a finite number.
    ThemeTokenOutOfRange {
        token: &'static str,
    },
    /// A packed colour had bits set above its 24 bits of red, green and blue.
    ColourOutOfRange {
        token: &'static str,
    },
    /// The scale lies outside [`crate::MINIMUM_SCALE`] to
    /// [`crate::MAXIMUM_SCALE`], or is not a finite number.
    ScaleOutOfRange,
    TextTooLong {
        field: TextField,
        maximum_bytes: usize,
    },
    TooManyRows {
        maximum: usize,
    },
    TooManyNotices {
        maximum: usize,
    },
    TooManyFallbackFonts {
        maximum: usize,
    },
    /// The selected row is not one of the rows.
    SelectedRowOutOfRange,
    /// A row's icon is not the icon size at this scale, or its pixels are
    /// not exactly that square.
    IconSizeMismatch {
        row: usize,
        expected_side_pixels: u32,
    },
    /// The theme's font could not be read as a font. A fallback font that
    /// cannot be read is skipped and counted instead, since the frame can
    /// still be drawn without it.
    PrimaryFontUnreadable,
    /// The destination was not exactly the frame's length; nothing was
    /// written.
    DestinationLengthMismatch {
        expected_bytes: usize,
        actual_bytes: usize,
    },
}

impl fmt::Display for TextField {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Query => formatter.write_str("the query"),
            Self::MarkedText => formatter.write_str("the text being composed"),
            Self::QueryAfterMarked => {
                formatter.write_str("the query with the text after the composition")
            }
            Self::Placeholder => formatter.write_str("the placeholder"),
            Self::ResultCount => formatter.write_str("the result count"),
            Self::Title { row } => write!(formatter, "the title of row {row}"),
            Self::Detail { row } => write!(formatter, "the detail line of row {row}"),
            Self::Neighbours { row } => write!(formatter, "the neighbours' line of row {row}"),
            Self::Notice { index } => write!(formatter, "notice {index}"),
        }
    }
}

impl fmt::Display for DrawnPanelError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ThemeTokenOutOfRange { token } => {
                write!(formatter, "the theme token {token} is out of range")
            }
            Self::ColourOutOfRange { token } => {
                write!(formatter, "the colour {token} has bits above 0xffffff")
            }
            Self::ScaleOutOfRange => formatter.write_str("the scale is out of range"),
            Self::TextTooLong {
                field,
                maximum_bytes,
            } => write!(formatter, "{field} is longer than {maximum_bytes} bytes"),
            Self::TooManyRows { maximum } => write!(formatter, "more than {maximum} rows"),
            Self::TooManyNotices { maximum } => write!(formatter, "more than {maximum} notices"),
            Self::TooManyFallbackFonts { maximum } => {
                write!(formatter, "more than {maximum} fallback fonts")
            }
            Self::SelectedRowOutOfRange => {
                formatter.write_str("the selected row is not one of the rows")
            }
            Self::IconSizeMismatch {
                row,
                expected_side_pixels,
            } => write!(
                formatter,
                "the icon of row {row} is not {expected_side_pixels} pixels square"
            ),
            Self::PrimaryFontUnreadable => formatter.write_str("the theme's font cannot be read"),
            Self::DestinationLengthMismatch {
                expected_bytes,
                actual_bytes,
            } => write!(
                formatter,
                "the destination is {actual_bytes} bytes, not the frame's {expected_bytes}"
            ),
        }
    }
}

impl std::error::Error for DrawnPanelError {}
