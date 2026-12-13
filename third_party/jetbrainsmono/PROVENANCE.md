# JetBrains Mono, vendored

The Thyme theme's font (section 13), carried in the macOS panel's resource
bundle and registered for the panel's own process only, so nothing is
installed on the system.

- **Upstream:** JetBrains/JetBrainsMono, release `v2.304`, commit
  `cd5227bd1f61dff3bbd6c814ceaf7ffd95e947d9`.
- **Licence:** SIL Open Font License 1.1, in `OFL.txt` beside the font.
- **Files:** `JetBrainsMono-Regular.ttf` (273,900 bytes) and `OFL.txt`, kept
  verbatim (datum 0.13). Neither is ever edited, reformatted or subset; the
  repository checks skip both through `VENDORED_PATHS`.
- **Taken from:** the author's Thyme repository, `third_party`, last changed
  there by commit `f9285fd7d25bc4bb95e580f8f84ad779cbcaa694` (13 October
  2026), which vendored the same release.
- **Digests:** `SHA256SUMS` beside the files, SHA-256 of the bytes as the tree
  stores them. Both files have LF line endings only and the tree does not
  normalise them, so the stored and upstream forms are the same bytes. The git
  blob identifiers equal the upstream blobs Thyme records:
  `dff66cc50702c75abd025dcf49f62a4dcc2d72de` for the font and
  `8bee4148c1d54dbf5dae6d6c117fc80414266abb` for the licence.
- **Verified by:** `PanelResourcesTests` in `products/tfii-panel`, which
  computes each file's SHA-256 from the built resource bundle and compares it
  with `SHA256SUMS`; from a shell, `shasum -a 256 -c SHA256SUMS` in this
  folder.

The dependency record (datum 0.13) is in the macOS panel's Plan record.
