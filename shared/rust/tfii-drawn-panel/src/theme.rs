//! The theme as the renderer draws it: every token of the shared theme format
//! (shared/theme/README.md) with each `system` value already resolved by the
//! platform, and the accessibility overrides already applied (section 13). The
//! font family is not here: the platform supplies the font itself.

use crate::{DrawnPanelError, PanelColour};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PanelTheme {
    pub panel_fill: PanelColour,
    pub primary_text: PanelColour,
    pub secondary_text: PanelColour,
    pub dim_text: PanelColour,
    pub divider_colour: PanelColour,
    pub selection_fill: PanelColour,
    pub selection_text: PanelColour,
    pub outline_colour: PanelColour,
    pub glow_colour: PanelColour,
    pub outline_width: f64,
    pub glow_passes: u32,
    pub glow_radius: f64,
    pub glow_strength: f64,
    pub corner_radius: f64,
    pub query_font_size: f64,
    pub title_font_size: f64,
    pub detail_font_size: f64,
    pub divider_width: f64,
    pub panel_width: f64,
    pub padding_horizontal: f64,
    pub padding_vertical: f64,
    pub query_to_divider: f64,
    pub divider_to_list: f64,
    pub row_pitch: f64,
    pub title_to_context_baseline: f64,
    pub icon_size: f64,
    pub icon_to_text: f64,
    pub selection_inset: f64,
    pub selection_corner_radius: f64,
    pub visible_rows: u32,
}

/// A numeric token's bounds, inclusive, as the theme schema states them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TokenBound {
    pub token: &'static str,
    pub minimum: f64,
    pub maximum: f64,
}

/// The schema's bounds for every numeric token. The schema is the one
/// definition; this copy exists because the crate is pure and reads no
/// files, and a test fails if the two ever differ (datum 0.7).
pub const NUMERIC_TOKEN_BOUNDS: [TokenBound; 21] = [
    bound("outline_width", 0.5, 8.0),
    bound("glow_passes", 1.0, 4.0),
    bound("glow_radius", 1.0, 16.0),
    bound("glow_strength", 0.0, 1.0),
    bound("corner_radius", 0.0, 48.0),
    bound("query_font_size", 6.0, 72.0),
    bound("title_font_size", 6.0, 72.0),
    bound("detail_font_size", 6.0, 72.0),
    bound("divider_width", 0.5, 4.0),
    bound("panel_width", 320.0, 1600.0),
    bound("padding_horizontal", 0.0, 64.0),
    bound("padding_vertical", 0.0, 64.0),
    bound("query_to_divider", 0.0, 64.0),
    bound("divider_to_list", 0.0, 64.0),
    bound("row_pitch", 12.0, 160.0),
    bound("title_to_context_baseline", 6.0, 80.0),
    bound("icon_size", 8.0, 64.0),
    bound("icon_to_text", 0.0, 64.0),
    bound("selection_inset", 0.0, 32.0),
    bound("selection_corner_radius", 0.0, 32.0),
    bound("visible_rows", 1.0, 20.0),
];

const fn bound(token: &'static str, minimum: f64, maximum: f64) -> TokenBound {
    TokenBound {
        token,
        minimum,
        maximum,
    }
}

impl PanelTheme {
    /// The value of a numeric token by its name in the theme format.
    #[must_use]
    pub fn numeric_token(&self, token: &str) -> Option<f64> {
        let value = match token {
            "outline_width" => self.outline_width,
            "glow_passes" => f64::from(self.glow_passes),
            "glow_radius" => self.glow_radius,
            "glow_strength" => self.glow_strength,
            "corner_radius" => self.corner_radius,
            "query_font_size" => self.query_font_size,
            "title_font_size" => self.title_font_size,
            "detail_font_size" => self.detail_font_size,
            "divider_width" => self.divider_width,
            "panel_width" => self.panel_width,
            "padding_horizontal" => self.padding_horizontal,
            "padding_vertical" => self.padding_vertical,
            "query_to_divider" => self.query_to_divider,
            "divider_to_list" => self.divider_to_list,
            "row_pitch" => self.row_pitch,
            "title_to_context_baseline" => self.title_to_context_baseline,
            "icon_size" => self.icon_size,
            "icon_to_text" => self.icon_to_text,
            "selection_inset" => self.selection_inset,
            "selection_corner_radius" => self.selection_corner_radius,
            "visible_rows" => f64::from(self.visible_rows),
            _ => return None,
        };
        Some(value)
    }

    /// Checks every numeric token against its bound, in the table's order.
    ///
    /// # Errors
    ///
    /// [`DrawnPanelError::ThemeTokenOutOfRange`] naming the first token that
    /// is not a finite number within its bound.
    pub fn check(&self) -> Result<(), DrawnPanelError> {
        for token_bound in NUMERIC_TOKEN_BOUNDS {
            let within = self.numeric_token(token_bound.token).is_some_and(|value| {
                value.is_finite() && value >= token_bound.minimum && value <= token_bound.maximum
            });
            if !within {
                return Err(DrawnPanelError::ThemeTokenOutOfRange {
                    token: token_bound.token,
                });
            }
        }
        Ok(())
    }

    /// Whether a glow is drawn at all: a strength of 0 draws none.
    /// Every numeric token at its maximum, for the bound on a frame's size.
    pub(crate) fn largest() -> Self {
        let maximum = |token: &str| {
            NUMERIC_TOKEN_BOUNDS
                .iter()
                .find(|token_bound| token_bound.token == token)
                .map_or(0.0, |token_bound| token_bound.maximum)
        };
        let whole = |token: &str| crate::frame::float_to_pixels(maximum(token));
        let black = PanelColour::new(0, 0, 0);
        Self {
            panel_fill: black,
            primary_text: black,
            secondary_text: black,
            dim_text: black,
            divider_colour: black,
            selection_fill: black,
            selection_text: black,
            outline_colour: black,
            glow_colour: black,
            outline_width: maximum("outline_width"),
            glow_passes: whole("glow_passes"),
            glow_radius: maximum("glow_radius"),
            glow_strength: maximum("glow_strength"),
            corner_radius: maximum("corner_radius"),
            query_font_size: maximum("query_font_size"),
            title_font_size: maximum("title_font_size"),
            detail_font_size: maximum("detail_font_size"),
            divider_width: maximum("divider_width"),
            panel_width: maximum("panel_width"),
            padding_horizontal: maximum("padding_horizontal"),
            padding_vertical: maximum("padding_vertical"),
            query_to_divider: maximum("query_to_divider"),
            divider_to_list: maximum("divider_to_list"),
            row_pitch: maximum("row_pitch"),
            title_to_context_baseline: maximum("title_to_context_baseline"),
            icon_size: maximum("icon_size"),
            icon_to_text: maximum("icon_to_text"),
            selection_inset: maximum("selection_inset"),
            selection_corner_radius: maximum("selection_corner_radius"),
            visible_rows: whole("visible_rows"),
        }
    }

    pub(crate) fn draws_glow(&self) -> bool {
        self.glow_strength > 0.0
    }
}
