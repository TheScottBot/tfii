/*
 * The C ABI of tfii-drawn-panel-ffi over two rules the panels share with
 * the rest of tfii, so the Windows panel's C# and the macOS panel's Swift
 * reach each one where it lives rather than holding a copy: lending the foreground before a focus
 * (specification section 9, WD23) and the displayable text rule for
 * provider text (section 13, F1). The tray icon's ABI is in
 * tfii_drawn_panel_ffi.h and the drawn panel's in tfii_drawn_panel.h.
 *
 * Kept by hand beside src/panel_rules.rs; tests/panel_rules_abi.rs fails if
 * a value or a declaration here differs from the library.
 */
#ifndef TFII_PANEL_RULES_H
#define TFII_PANEL_RULES_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/* What lending came to. Whatever it is, the caller sends focus. */
#define TFII_LENDING_LENT 0
#define TFII_LENDING_REFUSED 1
#define TFII_LENDING_NO_PROCESS_KNOWN 2
#define TFII_LENDING_NO_LENDER 3
#define TFII_LENDING_INVALID_ARGUMENT 4
#define TFII_LENDING_INTERNAL_FAILURE 5

/* The longest providers listing read, in bytes, the protocol's largest message. */
#define TFII_LENDING_MAXIMUM_PROVIDERS_BYTES 4194304u

#define TFII_DISPLAYABLE_TEXT_OK 0
#define TFII_DISPLAYABLE_TEXT_INVALID_ARGUMENT 1
#define TFII_DISPLAYABLE_TEXT_DESTINATION_TOO_SMALL 2
#define TFII_DISPLAYABLE_TEXT_INTERNAL_FAILURE 3

/*
 * Lends the foreground to the process of the one live session of the
 * provider named by provider_id (UTF-8), as the providers array of a
 * providers.list result (protocol 0.2, JSON, UTF-8) lists it, with
 * AllowSetForegroundWindow, never to every process nor to process 0. On
 * TFII_LENDING_LENT and TFII_LENDING_REFUSED the process is written to
 * lent_process_id, and on every other status 0 is; lent_process_id may be
 * null. A pointer may be null only with a length of 0.
 */
int32_t tfii_lend_foreground(const uint8_t *provider_id, size_t provider_id_length,
                             const uint8_t *providers_json, size_t providers_json_length,
                             uint32_t *lent_process_id);

/*
 * Writes text (UTF-8) as it may be shown to destination, by the rule every
 * tfii consumer shows provider text by, and its length in bytes to
 * written_length, which may be null. The rule only removes characters, so a
 * destination as long as the text is always enough. On any status but
 * TFII_DISPLAYABLE_TEXT_OK nothing is written to destination and 0 to
 * written_length.
 */
int32_t tfii_displayable_text(const uint8_t *text, size_t text_length, uint8_t *destination,
                              size_t destination_capacity, size_t *written_length);

#ifdef __cplusplus
}
#endif

#endif /* TFII_PANEL_RULES_H */
