//! What both fuzz targets read: the vendored theme font, and a theme and
//! texts read from the fuzzer's bytes.

use tfii_drawn_panel::{NUMERIC_TOKEN_BOUNDS, PanelColour, PanelTheme};

/// The Thyme theme's font, vendored in the repository.
pub static THEME_FONT: &[u8] =
    include_bytes!("../../../../../third_party/jetbrainsmono/JetBrainsMono-Regular.ttf");

/// Reads the fuzzer's bytes in order, giving zeros once they run out.
pub struct ByteReader<'bytes> {
    pub remaining: &'bytes [u8],
}

impl<'bytes> ByteReader<'bytes> {
    pub fn byte(&mut self) -> u8 {
        match self.remaining.split_first() {
            Some((first, rest)) => {
                self.remaining = rest;
                *first
            }
            None => 0,
        }
    }

    /// A value within the bounds, or one byte in sixteen just past them.
    pub fn token(&mut self, minimum: f64, maximum: f64) -> f64 {
        let choice = self.byte();
        let share = f64::from(self.byte()) / 255.0;
        match choice % 16 {
            0 => minimum - 1.0,
            1 => maximum + share,
            _ => minimum + (maximum - minimum) * share,
        }
    }

    pub fn colour(&mut self) -> PanelColour {
        PanelColour::new(self.byte(), self.byte(), self.byte())
    }

    /// Up to `limit` bytes of text, cut at a scalar boundary.
    pub fn text(&mut self, limit: usize) -> &'bytes str {
        let wanted = usize::from(self.byte()) * limit / 255;
        let taken = wanted.min(self.remaining.len());
        let (candidate, rest) = self.remaining.split_at(taken);
        self.remaining = rest;
        match std::str::from_utf8(candidate) {
            Ok(text) => text,
            Err(utf8_error) => {
                std::str::from_utf8(&candidate[..utf8_error.valid_up_to()]).unwrap_or_default()
            }
        }
    }
}

pub fn whole(value: f64) -> u32 {
    if value.is_finite() && value >= 0.0 && value <= 64.0 {
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "checked between 0 and 64 just here"
        )]
        let rounded = value.round() as u32;
        rounded
    } else {
        0
    }
}

pub fn theme_from(reader: &mut ByteReader) -> PanelTheme {
    let mut values = [0.0; NUMERIC_TOKEN_BOUNDS.len()];
    for (value, token_bound) in values.iter_mut().zip(NUMERIC_TOKEN_BOUNDS) {
        // Sizes past the largest panel only slow the fuzzer: keep the
        // panel narrow and short while still crossing the bounds.
        let maximum = match token_bound.token {
            "panel_width" => 700.0,
            "row_pitch" => 80.0,
            "visible_rows" => 8.0,
            _ => token_bound.maximum,
        };
        *value = reader.token(token_bound.minimum, maximum);
    }
    let token = |name: &str| {
        NUMERIC_TOKEN_BOUNDS
            .iter()
            .position(|token_bound| token_bound.token == name)
            .map_or(0.0, |position| values[position])
    };
    PanelTheme {
        panel_fill: reader.colour(),
        primary_text: reader.colour(),
        secondary_text: reader.colour(),
        dim_text: reader.colour(),
        divider_colour: reader.colour(),
        selection_fill: reader.colour(),
        selection_text: reader.colour(),
        outline_colour: reader.colour(),
        glow_colour: reader.colour(),
        outline_width: token("outline_width"),
        glow_passes: whole(token("glow_passes")),
        glow_radius: token("glow_radius"),
        glow_strength: token("glow_strength"),
        corner_radius: token("corner_radius"),
        query_font_size: token("query_font_size"),
        title_font_size: token("title_font_size"),
        detail_font_size: token("detail_font_size"),
        divider_width: token("divider_width"),
        panel_width: token("panel_width"),
        padding_horizontal: token("padding_horizontal"),
        padding_vertical: token("padding_vertical"),
        query_to_divider: token("query_to_divider"),
        divider_to_list: token("divider_to_list"),
        row_pitch: token("row_pitch"),
        title_to_context_baseline: token("title_to_context_baseline"),
        icon_size: token("icon_size"),
        icon_to_text: token("icon_to_text"),
        selection_inset: token("selection_inset"),
        selection_corner_radius: token("selection_corner_radius"),
        visible_rows: whole(token("visible_rows")),
    }
}
