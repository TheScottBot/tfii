//! The drawn panel's renderer (specification section 13, The drawn panel;
//! WE14), in one test binary so every module shares one support module
//! (datum 0.7).

#[path = "drawn_panel/altered_fonts.rs"]
mod altered_fonts;
#[path = "drawn_panel/blank_glyphs.rs"]
mod blank_glyphs;
#[path = "drawn_panel/buffers.rs"]
mod buffers;
#[path = "drawn_panel/failed_shaping.rs"]
mod failed_shaping;
#[path = "drawn_panel/glyph_placement.rs"]
mod glyph_placement;
#[path = "drawn_panel/golden_images.rs"]
mod golden_images;
#[path = "drawn_panel/input_bounds.rs"]
mod input_bounds;
#[path = "drawn_panel/layout_tokens.rs"]
mod layout_tokens;
#[path = "drawn_panel/scripts.rs"]
mod scripts;
#[path = "drawn_panel/support.rs"]
mod support;
#[path = "drawn_panel/theme_schema.rs"]
mod theme_schema;
#[path = "drawn_panel/totality.rs"]
mod totality;
