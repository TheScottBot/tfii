//! A valid theme as the C ABI takes it, for every test that draws through it.

use tfii_drawn_panel_ffi::TfiiDrawnPanelTheme;

/// Thyme's values, written out: the renderer's own tests read thyme.json;
/// here they only need to be valid.
pub fn abi_theme() -> TfiiDrawnPanelTheme {
    TfiiDrawnPanelTheme {
        panel_fill_rgb: 0x0012_131c,
        primary_text_rgb: 0x00f8_94f8,
        secondary_text_rgb: 0x00c8_7ec8,
        dim_text_rgb: 0x00a8_6ea8,
        divider_colour_rgb: 0x00f5_9ef3,
        selection_fill_rgb: 0x00f8_94f8,
        selection_text_rgb: 0x0012_131c,
        outline_colour_rgb: 0x00f5_9ef3,
        glow_colour_rgb: 0x00f5_9ef3,
        outline_width: 1.0,
        glow_passes: 3,
        glow_radius: 8.0,
        glow_strength: 0.4,
        corner_radius: 8.0,
        query_font_size: 16.0,
        title_font_size: 14.0,
        detail_font_size: 11.0,
        divider_width: 1.0,
        panel_width: 640.0,
        padding_horizontal: 24.0,
        padding_vertical: 16.0,
        query_to_divider: 16.0,
        divider_to_list: 10.0,
        row_pitch: 40.0,
        title_to_context_baseline: 18.0,
        icon_size: 12.0,
        icon_to_text: 10.0,
        selection_inset: 8.0,
        selection_corner_radius: 6.0,
        visible_rows: 6,
    }
}
