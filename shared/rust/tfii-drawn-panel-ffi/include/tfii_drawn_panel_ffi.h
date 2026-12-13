/*
 * The C ABI of tfii-drawn-panel-ffi: the tray icon, for the macOS panel's
 * Swift and the Windows panel's C#. The drawn panel's ABI is in
 * tfii_drawn_panel.h beside it.
 *
 * Kept by hand beside src/lib.rs; tests/tray_icon_abi.rs fails if a value or
 * a declaration here differs from the library.
 *
 * Every function checks its arguments and returns a status; on any status
 * but TFII_TRAY_ICON_STATUS_OK the destination is not written, except after
 * TFII_TRAY_ICON_STATUS_INTERNAL_FAILURE, a fault caught inside the library
 * before it could cross the ABI, when it may hold part of an icon.
 */
#ifndef TFII_DRAWN_PANEL_FFI_H
#define TFII_DRAWN_PANEL_FFI_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/* Statuses. */
#define TFII_TRAY_ICON_STATUS_OK 0
#define TFII_TRAY_ICON_STATUS_NULL_DESTINATION 1
#define TFII_TRAY_ICON_STATUS_SIZE_OUT_OF_RANGE 2
#define TFII_TRAY_ICON_STATUS_DESTINATION_LENGTH_MISMATCH 3
#define TFII_TRAY_ICON_STATUS_COLOUR_OUT_OF_RANGE 4
#define TFII_TRAY_ICON_STATUS_UNKNOWN_STATE 5
#define TFII_TRAY_ICON_STATUS_INTERNAL_FAILURE 6

/* States: any other value is refused with TFII_TRAY_ICON_STATUS_UNKNOWN_STATE. */
#define TFII_TRAY_ICON_STATE_ACTIVE 0u
#define TFII_TRAY_ICON_STATE_MUTED 1u

/* Sizes outside these bounds, in pixels, are refused, never clamped. */
#define TFII_TRAY_ICON_MINIMUM_PIXELS 8u
#define TFII_TRAY_ICON_MAXIMUM_PIXELS 256u
#define TFII_TRAY_ICON_BYTES_PER_PIXEL 4u

/*
 * The exact length in bytes of a buffer for an icon of size_pixels square,
 * or 0 when the size is outside the bounds or a fault inside the library
 * was caught.
 */
size_t tfii_tray_icon_buffer_length(uint32_t size_pixels);

/*
 * Draws the tray icon: a rounded tile in panel_fill_rgb, edged in
 * outline_colour_rgb, with an interrobang in primary_text_rgb, each colour
 * 0xRRGGBB. Muted moves the outline and the interrobang three eighths of the
 * way from the tile's colour.
 *
 * The buffer is square, top row first, four bytes a pixel in the order blue,
 * green, red, alpha, premultiplied by alpha: on macOS a CGImage with
 * kCGBitmapByteOrder32Little | kCGImageAlphaPremultipliedFirst; on Windows a
 * 32 bit top down DIB section for CreateIconIndirect.
 *
 * destination must be valid for destination_length bytes, which must equal
 * tfii_tray_icon_buffer_length(size_pixels), and not be used by anything
 * else during the call.
 */
int32_t tfii_tray_icon_render(uint32_t size_pixels, uint32_t panel_fill_rgb,
                              uint32_t outline_colour_rgb, uint32_t primary_text_rgb,
                              uint32_t state, uint8_t *destination,
                              size_t destination_length);

/*
 * Draws the interrobang alone, for a macOS template image with the System
 * theme: the same layout, every colour byte 0, the shape in alpha. Muted keeps
 * three eighths of the opacity.
 */
int32_t tfii_tray_icon_render_template_mask(uint32_t size_pixels, uint32_t state,
                                            uint8_t *destination,
                                            size_t destination_length);

#ifdef __cplusplus
}
#endif

#endif /* TFII_DRAWN_PANEL_FFI_H */
