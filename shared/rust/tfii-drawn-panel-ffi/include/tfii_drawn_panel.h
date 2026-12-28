/*
 * The C ABI of the drawn panel (section 13, WD21), in tfii-drawn-panel-ffi
 * beside the tray icon's tfii_drawn_panel_ffi.h, for the macOS panel's Swift
 * and the Windows panel's C#.
 *
 * Kept by hand beside src/drawn_panel.rs; tests/drawn_panel_abi.rs fails if
 * a value, a structure or a declaration here differs from the library.
 *
 * Every function checks its arguments and returns a status. Every count and
 * length is checked against its bound before the memory it describes is
 * read; on any status but TFII_DRAWN_PANEL_STATUS_OK the report is not
 * written, and neither is the destination, with one exception: after
 * TFII_DRAWN_PANEL_STATUS_INTERNAL_FAILURE the destination may hold part of
 * a frame, since a fault caught while drawing can come after drawing began,
 * and is to be discarded. Text is UTF-8, not terminated, and a text's
 * pointer may be null only when its length is 0.
 */
#ifndef TFII_DRAWN_PANEL_H
#define TFII_DRAWN_PANEL_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/* Statuses. */
#define TFII_DRAWN_PANEL_STATUS_OK 0
#define TFII_DRAWN_PANEL_STATUS_NULL_ARGUMENT 1
#define TFII_DRAWN_PANEL_STATUS_THEME_TOKEN_OUT_OF_RANGE 2
#define TFII_DRAWN_PANEL_STATUS_COLOUR_OUT_OF_RANGE 3
#define TFII_DRAWN_PANEL_STATUS_SCALE_OUT_OF_RANGE 4
#define TFII_DRAWN_PANEL_STATUS_TEXT_TOO_LONG 5
#define TFII_DRAWN_PANEL_STATUS_TOO_MANY_ROWS 6
#define TFII_DRAWN_PANEL_STATUS_TOO_MANY_NOTICES 7
#define TFII_DRAWN_PANEL_STATUS_TOO_MANY_FALLBACK_FONTS 8
#define TFII_DRAWN_PANEL_STATUS_SELECTED_ROW_OUT_OF_RANGE 9
#define TFII_DRAWN_PANEL_STATUS_ICON_SIZE_MISMATCH 10
#define TFII_DRAWN_PANEL_STATUS_PRIMARY_FONT_UNREADABLE 11
#define TFII_DRAWN_PANEL_STATUS_DESTINATION_LENGTH_MISMATCH 12
#define TFII_DRAWN_PANEL_STATUS_TEXT_NOT_UTF8 13
#define TFII_DRAWN_PANEL_STATUS_NO_FONTS 14
#define TFII_DRAWN_PANEL_STATUS_FACE_NOT_FOUND 15
#define TFII_DRAWN_PANEL_STATUS_INTERNAL_FAILURE 16

/* A renderer: what is kept between frames. Opaque. */
typedef struct TfiiDrawnPanelRenderer TfiiDrawnPanelRenderer;

typedef struct TfiiDrawnPanelText {
    const uint8_t *utf8;
    size_t length;
} TfiiDrawnPanelText;

/* A font file's bytes, usually mapped, and which face of a collection. */
typedef struct TfiiDrawnPanelFont {
    const uint8_t *bytes;
    size_t length;
    uint32_t face_index;
} TfiiDrawnPanelFont;

/*
 * The theme with every system value resolved; colours are 0xRRGGBB. The
 * sizes come in name order, then the counts, then the colours.
 */
typedef struct TfiiDrawnPanelTheme {
    double corner_radius;
    double detail_font_size;
    double divider_to_list;
    double divider_width;
    double glow_radius;
    double glow_strength;
    double icon_size;
    double icon_to_text;
    double outline_width;
    double padding_horizontal;
    double padding_vertical;
    double panel_width;
    double query_font_size;
    double query_to_divider;
    double row_pitch;
    double selection_corner_radius;
    double selection_inset;
    double title_font_size;
    double title_to_context_baseline;
    uint32_t glow_passes;
    uint32_t visible_rows;
    uint32_t panel_fill_rgb;
    uint32_t primary_text_rgb;
    uint32_t secondary_text_rgb;
    uint32_t dim_text_rgb;
    uint32_t divider_colour_rgb;
    uint32_t selection_fill_rgb;
    uint32_t selection_text_rgb;
    uint32_t outline_colour_rgb;
    uint32_t glow_colour_rgb;
} TfiiDrawnPanelTheme;

/*
 * One result. neighbours is the line under the detail line, empty for a row
 * of two lines, with the bound and checks of detail. icon_bgra is null for
 * no icon; otherwise it holds icon_side_pixels squared pixels, premultiplied
 * BGRA, icon_length bytes.
 */
typedef struct TfiiDrawnPanelRow {
    TfiiDrawnPanelText title;
    TfiiDrawnPanelText detail;
    TfiiDrawnPanelText neighbours;
    uint32_t unavailable;
    uint32_t icon_side_pixels;
    const uint8_t *icon_bgra;
    size_t icon_length;
} TfiiDrawnPanelRow;

/*
 * What one frame shows; selected_row is read only when has_selection is
 * nonzero. query_after_marked is the typed text after the marked text, when
 * a word within the query is reconverted: drawn after it, not underlined,
 * with the caret at the end of the marked text. It shares the query's bound
 * with query.
 */
typedef struct TfiiDrawnPanelFrame {
    TfiiDrawnPanelText query;
    TfiiDrawnPanelText marked_text;
    TfiiDrawnPanelText query_after_marked;
    TfiiDrawnPanelText placeholder;
    TfiiDrawnPanelText result_count;
    const TfiiDrawnPanelRow *rows;
    size_t row_count;
    uint32_t has_selection;
    size_t selected_row;
    size_t scroll_anchor_row;
    const TfiiDrawnPanelText *notices;
    size_t notice_count;
    double scale;
} TfiiDrawnPanelFrame;

/* A rectangle in the frame's pixels, top left origin, y downwards. */
typedef struct TfiiDrawnPanelRect {
    double left;
    double top;
    double width;
    double height;
} TfiiDrawnPanelRect;

/*
 * What a frame drew and where. From the top of list down stand the notices,
 * notice_slots times three_line_row_height, then visible_row_count whole
 * rows from first_visible_row, one under the other with nothing between
 * them, each three_line_row_height high when its neighbours is not empty and
 * two_line_row_height when it is. The heights are in pixels, unrounded.
 * missing_glyphs counts the characters no font could draw, each shown as an
 * empty box: no font has the character, or those that have it have nothing
 * to draw it with. undrawable_glyphs counts the glyphs that should be seen
 * and are not, found only as they were drawn, such as an image that does not
 * decode. unreadable_fallback_fonts counts the fallback fonts that could not
 * be read as fonts, and those that failed to shape text they have the
 * characters of: each was skipped, and a later font asked. A font that has
 * characters and cannot draw them is passed over too, and is not counted.
 */
typedef struct TfiiDrawnPanelReport {
    uint32_t width_pixels;
    uint32_t height_pixels;
    TfiiDrawnPanelRect panel;
    TfiiDrawnPanelRect query_field;
    TfiiDrawnPanelRect caret;
    TfiiDrawnPanelRect result_count;
    TfiiDrawnPanelRect list;
    double row_text_left;
    double two_line_row_height;
    double three_line_row_height;
    uint32_t notice_slots;
    size_t first_visible_row;
    size_t visible_row_count;
    uint32_t missing_glyphs;
    uint32_t undrawable_glyphs;
    uint32_t unreadable_fallback_fonts;
    uint32_t notices_cut;
} TfiiDrawnPanelReport;

/* Makes a renderer, holding nothing until it draws; null if out of memory. */
TfiiDrawnPanelRenderer *tfii_drawn_panel_renderer_create(void);

/* Destroys a renderer and everything it holds. Null does nothing. */
void tfii_drawn_panel_renderer_destroy(TfiiDrawnPanelRenderer *renderer);

/* The bytes a renderer holds between frames; 0 for null. */
size_t tfii_drawn_panel_renderer_held_bytes(const TfiiDrawnPanelRenderer *renderer);

/* Gives back everything a renderer holds, as when the panel is dismissed. */
void tfii_drawn_panel_renderer_release(TfiiDrawnPanelRenderer *renderer);

/*
 * The size in pixels of every frame drawn with this theme, fonts and scale.
 * fonts holds font_count fonts: the theme's first, then the fallbacks in
 * order. The sizes are written only on success.
 */
int32_t tfii_drawn_panel_frame_size(const TfiiDrawnPanelTheme *theme,
                                    const TfiiDrawnPanelFont *fonts, size_t font_count,
                                    double scale, uint32_t *width_pixels,
                                    uint32_t *height_pixels);

/*
 * Draws a frame into destination, which must be exactly width times height
 * times 4 bytes: top row first, four bytes a pixel in the order blue, green,
 * red, alpha, premultiplied by alpha. On macOS a CGImage with
 * kCGBitmapByteOrder32Little | kCGImageAlphaPremultipliedFirst. Writes the
 * report on success only.
 */
int32_t tfii_drawn_panel_render(TfiiDrawnPanelRenderer *renderer,
                                const TfiiDrawnPanelTheme *theme,
                                const TfiiDrawnPanelFont *fonts, size_t font_count,
                                const TfiiDrawnPanelFrame *frame, uint8_t *destination,
                                size_t destination_length, TfiiDrawnPanelReport *report);

/*
 * Which face of a font file carries a PostScript name, as CoreText names a
 * fallback font. A file of one face is that face. Writes face_index on
 * success only.
 */
int32_t tfii_drawn_panel_face_index(const uint8_t *font_bytes, size_t font_length,
                                    const uint8_t *postscript_name, size_t name_length,
                                    uint32_t *face_index);

#ifdef __cplusplus
}
#endif

#endif /* TFII_DRAWN_PANEL_H */
