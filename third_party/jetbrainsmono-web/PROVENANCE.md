# JetBrains Mono for web pages, vendored

The Thyme theme's font as the browser extension's options page loads it, from
the extension itself, so opening the page contacts no one.

- **Upstream:** JetBrains/JetBrainsMono, release `v2.304`, commit
  `cd5227bd1f61dff3bbd6c814ceaf7ffd95e947d9`,
  `fonts/webfonts/JetBrainsMono-Regular.woff2`: the release the panel's own
  copy, in `../jetbrainsmono`, is from.
- **Licence:** SIL Open Font License 1.1, in `../jetbrainsmono/OFL.txt`, which
  the extension's build puts beside the font. It reserves no font name.
- **File:** `JetBrainsMono-Regular.woff2` (92,164 bytes), kept verbatim and
  never subset (datum 0.13). It is in a folder of its own because the panel
  bundles the whole of the other.
- **Digest:** `SHA256SUMS`. The git blob identifier is upstream's,
  `40da427651937ac3b65ea6842f9448a810f719c6`.
- **Verified by:** `assembled-extension.test.ts` in the browser extension, on
  the font each built extension holds.
