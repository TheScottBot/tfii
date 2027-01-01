# Changelog: shared

Per tag, as the engineering datum's Stage three asks: the protocol schema's
digest built against, every change to shared code since the previous tag,
and which author gates were cleared at which commit. The repository's own
CHANGELOG.md says what applies to every product.

## Unreleased

- `tfii-repository-checks` gains `required-documents`, which refuses a product
  without the documents the datum always requires (T87).
- `tfii-protocol` names its workspace, so Dependabot can find it.
- `tfii-client` gives each focus request the time it arrived (T89).
- `theme/thyme.json` is the file of release 1.1.0 of punkdev-fyi/thyme-theme,
  unchanged, and every commit checks it against the release's digest. Only its
  notes differ from before (T90).

## v0.3.2, 31 December 2026

Built against the protocol schema at protocol 0.3; its digest, and the author
gates outstanding, are in the repository's own CHANGELOG.md.

- `packaging/macos/tests/start-release.sh` starts each program of a release in
  CI, on the older versions of macOS (T82).
- `shared/experiments/macos/count-keys-pressed.swift` reports, in CI, whether
  macOS's count of keys pressed moves before a modifier change arrives (T82).

## v0.3.1, 31 December 2026

Built against the protocol schema at protocol 0.3; its digest, and the author
gates outstanding, are in the repository's own CHANGELOG.md.

- New crate `tfii-licence-notices`: writes the licences of every crate in the
  programs, for the Homebrew package (T81).
- `shared/rust/remap-builder-paths.sh`: a release build holds no path of the
  folders it was built in (T81).
- `tfii-repository-checks` refuses a real person's home folder in any file (T83).
- `tfii-provider-support` makes a title from an application's name alone (T84).

## v0.3.0, 30 December 2026

Built against the protocol schema at protocol 0.3; its digest, and the author
gates outstanding, are in the repository's own CHANGELOG.md.

- `tfii-program-identity`, a new crate, says which program a process is on
  macOS, by its signature and what the kernel holds of it (T78). New
  dependencies, on macOS only: `security-framework` 3.7.0 and
  `core-foundation` 0.10.1.
- `TRANSPORT.md` says which program a provider must be (specification revision
  51). The schema is unchanged.
- `tfii-provider-contract`: `processor_time` gives no cost off macOS, in
  place of the time on the wall, which a busy machine lengthens.
- The checks give the tests of random input a fixed seed; a nightly job draws
  other input, more of it.

## v0.2.0, 26 December 2026

Built against the protocol schema at protocol 0.3; its digest, and the author
gates outstanding, are in the repository's own CHANGELOG.md.

- `tfii-drawn-panel` draws a row's neighbour line under its detail line, in
  the same font and colours (T33, specification revision 32). The largest
  frame is 411,519,472 bytes, from 232,291,312.
- `tfii-drawn-panel` draws each row as tall as its own lines: the theme's
  `row_pitch`, and one detail line more with neighbours (T37, specification
  revision 33). Only whole rows are drawn, the selected one always among
  them. `FrameReport` gives `two_line_row` and `three_line_row` in place of
  `slot_zero_row` and `row_pitch_pixels`, and `row_geometry` takes the
  frame's rows.
- `tfii-drawn-panel-ffi`: `TfiiDrawnPanelReport` gives `row_text_left`,
  `two_line_row_height` and `three_line_row_height` in place of `slot_zero`,
  `slot_zero_text_left` and `row_pitch_pixels`, so a caller must be built with
  the new header.
- `tfii-drawn-panel-ffi`: `TfiiDrawnPanelRow` gains `neighbours` after
  `detail`, with the same bound and checks; empty means none. This changes
  the struct's layout, so a caller must be built with the new header.
- The built in themes' `visible_rows` is 5, from 8, and their `row_pitch`
  60.5 (Thyme) and 53 (System), from 46.5 and 40. The theme README says what
  both mean and how a row's height follows; the schema and its tokens are
  unchanged, so user themes keep working.
- The protocol's example search result carries a tab's place as `4 of 9`.
- `tfii-client`: on macOS the wait for the daemon watches the socket's
  directory and is woken when the daemon is ready (T41). A wait reports only
  a failure, as a `FailedWait`, in place of `WaitEvent` and `WaitEnded`;
  `wait_for_daemon` and `connect_waiting` take the place of their reporting
  forms. New dependency, on macOS only: `nix` 0.32.0, with its `event`
  feature.
- `tfii-provider-support`: `ProviderLines::failed_daemon_wait` gives both
  lines of a failed wait, in place of `waiting_for_daemon`,
  `daemon_wait_ended` and `daemon_wait`.
- `tfii-provider-contract`: the daemon double's socket takes its name once it
  is listening, as the daemon's does.
- `TRANSPORT.md`: the daemon's start order, the name `tfiid.new`, and how a
  provider waits on each platform.
- `tfii-client` and `tfii-foreground-lending`: `windows-sys` 0.101.0, from
  0.61.2, on Windows only; every binding they use is unchanged (T45).
- `tfii-provider-contract`: `waits` holds the 30 second backstop most Rust
  tests wait behind, and `HeldTime`, a clock that stands still until it is moved;
  the suite runs on it with `run_provider_contract_suite_in_held_time` (T47).
  The daemon double tells of each change in place of being looked at.
  `RawRead::Silent` is gone.
- `tfii-client`: on macOS `directory_watch::next_file_change` tells when a
  file may have changed, through symbolic links too (T48). No new dependency.
- `TRANSPORT.md`: how the browser bridge's native host waits for the daemon.
- `tfii-provider-contract`: `processor_time` gives what a piece of work cost
  its thread, for tests of a cost (T47). On macOS it uses `nix` with its
  `time` feature. No product contains this crate.
- `tfii-drawn-panel`: the tests of the README's limits count instructions
  and cycles in place of time, so a busy Mac does not fail them (T47). The limits are
  unchanged.

## v0.1.0, 25 December 2026

The first tag. Built against the protocol schema at protocol 0.3; its digest,
and the author gates outstanding, are in the repository's own CHANGELOG.md.

- The protocol schema, frozen at WE5 on 13 December 2026, with its generated
  types, codec, client library and provider contract suite (WE1, WE2, WE5),
  and filtered subscriptions (revision 22).
- The theme format, the tray icon and the drawn panel renderer (T14, T19,
  WE14), and the Windows experiment kit (E1, E2).
- The protocol README marked as the contract document (WE10).
- The tray icon crate writes the app icon's PNG images, with no new
  dependency, for `packaging/macos/make-app-icon.sh` (T10b).
- `SpawnedChild` in the provider contract crate: a child a test starts,
  killed and reaped when dropped, so a failing test leaves no process (T21).
- The Windows experiment kit's rerun (`-Rerun`) of experiments 9, 10, 12
  and 13, kit version 1.1.0: windows on another virtual desktop and Store
  application frames, event reliability for published windows only, focus
  granted by a foreground consumer with `AllowSetForegroundWindow`, Right
  Shift rounds, a yes or no per chord, a window summoned by a hot key and
  by a double tap, and a task repeating every minute; system window class
  names kept by the redaction (E3).
- Protocol 0.2: an optional `process_id` on each session of the `providers`
  result, with the Rust, Swift and TypeScript types regenerated (T23, WD23).
- Protocol 0.3: an optional `position` in a Thing's details, its place
  among the Things with the same parent from the same provider session
  (the new `Position`, 0 to 2^53 - 1), with the Rust, Swift, C# and
  TypeScript types regenerated and an example in `valid-messages.ndjson`
  (T30, revision 29).
- `tfii-csharp-codegen`, the generator of strict C# types from the schema
  for the Windows panel, its output checked for drift by the repository
  check (T12a, WD17).
- `tfii-rust-codegen` gains `schema_reading`, what the Swift and C#
  generators read from the schema the same way (names, literals, wrapped
  descriptions, object fields, choice selection, the protocol's fixed
  values), and `generator_testing`, the small schema and assertions their
  tests share; `tfii-swift-codegen` uses them, its output unchanged, and now
  also refuses a `ProtocolVersion` that does not require major then minor
  (T12a, datum 0.7).
- `tfii-drawn-panel-ffi` gains `tfii_lend_foreground` and
  `tfii_displayable_text` (`include/tfii_panel_rules.h`), so the Windows
  panel calls the lending decision and the displayable text rule rather
  than copying them (T12a).
- `tfii-drawn-panel-ffi`: `tfii_lend_foreground` and
  `tfii_displayable_text` write 0 to their output before any work, so a
  fault caught inside the library leaves the 0 the header promises (T12a).
- `tfii-foreground-lending`: which process a consumer lends the foreground
  to before a focus on Windows, and the one `AllowSetForegroundWindow` call
  (T23, WD23).
- The Windows test build kit (T25): the `windows-test-build` workflow,
  started by hand only, builds the daemon, the Windows window provider and
  the CLI in release with four PowerShell scripts that start them, guide a
  try of `tfii providers`, `list`, `search` and `focus --only-match`, stop
  exactly what they started, and bundle the results through the experiment
  kit's redaction. The experiment kit's `Protect-ExternalName` now also
  removes the folders of absolute paths outside the profile from error
  messages and external names; `Start-RedirectedProgram` can share the
  console and `Get-UnixMilliseconds` can take a time.
- The macOS installer offers a symbolic link, `~/.local/bin/tfii`, to the
  installed command line, so it runs by name without administrator rights:
  `--link-command` makes it, `--no-link-command` does not, and with neither
  it asks once at a terminal (no by default) and otherwise does not link.
  Anything else at that place is refused before any change; it says whether
  `~/.local/bin` is on PATH and never edits a shell file. The uninstaller
  removes the link only when it points at the installed `tfii`, and never
  `~/.local/bin`. The installer's closing steps say the panel asks on its
  first launch whether to start at login (T26).
- `tfii-displayable-text` keeps a variation selector only when Unicode
  registers it with the character before as a variation sequence, from
  `emoji-variation-sequences.txt` and `StandardizedVariants.txt` of Unicode
  17.0 and the Ideographic Variation Database of 3 August 2026, vendored
  unchanged in `data/` with the Unicode License v3; a whole class of bases
  (any emoji, any ideograph, a block) is no longer enough. The tables in
  `src/variation_sequences.rs` are generated from those files by the
  example `generate_variation_sequences` and checked against them by a
  test. The macOS panel now calls the rule through `tfii_displayable_text`
  and keeps no copy (T29).
- The configuration file of section 15 (T28): `configuration.json` in the
  `tfii` folder, JSON, format version 1, with its schema, README and sample
  files in `shared/configuration`, and the `tfii-configuration` crate that
  gives its place on macOS and Windows, reads it strictly and names the
  reason for a refusal by field and position, never by value. It holds the
  browser bridge's `index_private_windows` and `excluded_url_hosts`. A host
  rule that a URL parser reads as an address or cuts short is refused, and
  the crate writes and removes the last good copy,
  `configuration.last-good.json`.
- `tfii-provider-support`, what both window providers share, moved from
  them unchanged: the structured lines' event names and shapes, the counts
  by category, the change coalescer and `SessionEnd` (T22, T11's finding
  M3). Portable, depending on `tfii-client`, `tfii-protocol` and
  `serde_json` only.
- The example search response shows a browser tab's shorter context line,
  and `tfii-drawn-panel` tests that its arrows draw from the theme's font
  and that right to left titles keep their sides (T32, specification
  revision 31).
