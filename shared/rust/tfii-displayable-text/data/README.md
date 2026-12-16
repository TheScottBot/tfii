# Unicode data for the variation selector rule

The files the displayable text rule takes its registered variation sequences
from, vendored unchanged and read only as data. `src/variation_sequences.rs`
is generated from them by
`cargo run --quiet --package tfii-displayable-text --example generate_variation_sequences`,
and `tests/variation_sequences.rs` fails when that file differs from what
they generate. To move to a newer release, download the files again, replace
them here, update this table, and regenerate.

All four were fetched on 16 December 2026 over HTTPS from unicode.org.

| File | Source | Version | Bytes | SHA-256 |
| ---- | ------ | ------- | ----- | ------- |
| `emoji-variation-sequences.txt` | <https://www.unicode.org/Public/17.0.0/ucd/emoji/emoji-variation-sequences.txt> | Unicode 17.0 (file dated 30 January 2025) | 38,315 | `bb3d09ef03f206012c7532dd52dc0a21c9efddba0135ea4cf0d9201b8b9bba7e` |
| `StandardizedVariants.txt` | <https://www.unicode.org/Public/17.0.0/ucd/StandardizedVariants.txt> | Unicode 17.0.0 (file dated 30 July 2025) | 71,251 | `f55100b2fb11d3d75a37b8c1ab752192dbd1c4b12328c5ec6b38e3807c0ca597` |
| `IVD_Sequences.txt` | <https://www.unicode.org/ivd/data/2026-08-03/IVD_Sequences.txt> | Ideographic Variation Database 2026-08-03, the latest release listed at <https://www.unicode.org/ivd/> | 1,346,505 | `2b466659c2bfde1c52e60bd9fc883ab14dfa5c583df024b80352420265d2cd87` |
| `license.txt` | <https://www.unicode.org/license.txt> | Unicode License v3 | 1,995 | `e7a93b009565cfce55919a381437ac4db883e9da2126fa28b91d12732bc53d96` |

The three data files are Unicode data files under the Unicode License v3 in
`license.txt`, which asks that the licence travel with them.
