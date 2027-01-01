# Changelog: browser-bridge

Per tag, as the engineering datum's Stage three asks: the protocol schema's
digest built against, every change to shared code since the previous tag,
and which author gates were cleared at which commit. The repository's own
CHANGELOG.md says what applies to every product.

## Unreleased

- Every tab is reported as soon as the daemon is back. Sessions it never
  welcomed no longer count as failed, which could hold the tabs back for ten
  minutes (T89, specification
  revision 59).
- The options page's glow is the Thyme theme's, one shadow in place of two, so it
  is softer at the edge (T91, specification revision 61).
- The extension is 0.5.1, with the two changes above. The signed 0.5.1 holds the
  build of commit afcb131; its SHA-256 is
  `3dc80ce4b66db479f1011a25c3f1f538c3a37f5be37a0e20d3e9e1a9ab1f7bb5`.

## v0.3.2, 31 December 2026

Built against the protocol schema at protocol 0.3; its digest, and the author
gates outstanding, are in the repository's own CHANGELOG.md.

No change of its own.

## v0.3.1, 31 December 2026

Built against the protocol schema at protocol 0.3; its digest, and the author
gates outstanding, are in the repository's own CHANGELOG.md.

No change of its own.

## v0.3.0, 30 December 2026

Built against the protocol schema at protocol 0.3; its digest, and the author
gates outstanding, are in the repository's own CHANGELOG.md.

- On macOS, a native host signed with a certificate runs only when Edge, Chrome
  or Firefox, as signed by its vendor, or a browser added when it was built
  (`mise run browser:add`), started it (T78, specification revision
  51). Otherwise it exits with `native_host_start_refused` and one of
  `browser_not_recognised`, `browser_changed_since_start`, `browser_gone` and
  `own_signature_unreadable`. `native_host_started` says in
  `browser_signature_checked` whether it asked. `added-browsers` prints the
  browsers it was built with. The extension is unchanged.
- The options page has the look of the Thyme theme: its colours, outline and
  glow, dark whatever the browser's scheme is. The glow goes when more contrast
  or less transparency is asked for. Its font, JetBrains Mono, comes with the
  extension, so opening the page contacts no one.
- The extension's options hold a choice of how much of each tab is shared
  (T76): everything, which is the default and sends what 0.4.0 does;
  the title and the site alone; or the title alone. A title that is really an
  address is cut in the same way. The choice is kept in the extension only; the
  native host, its settings message and the configuration file are unchanged.
  Extension 0.4.0 put back over a choice of less reports nothing until its
  settings are saved again. The extension is 0.5.0 and has to be signed again
  for Firefox.
- A title left from an untitled page while its tab loads the next one stays cut
  before its `?` or `#`, as it was on its own page (T76). It was sent whole for
  that moment.
- `mise run firefox:publish` builds the Firefox add-on, has Mozilla sign it and
  checks what comes back; `firefox:install`, `firefox:check` and
  `firefox:build` do the rest (T73). The signing is this repository's own code,
  with no package (T74). The extension is unchanged.
- **Someone who has private windows on in the configuration file must now
  also turn them on in the extension's options.** Until then they are left
  out.
- The extension holds excluded hosts and the private window choice of its own,
  set on an options page (T71, specification revision 47). The configuration
  file adds to what is left out and can no longer loosen it. Hosts already in
  the file stay left out with nothing to do; the page can copy them into the
  extension's list. The extension asks for one more permission, `storage`,
  and is 0.4.0. The native host and its settings message are unchanged.
- The options page refuses a line with punctuation no host name has, such as
  `*.bank.example`, or with two dots together. A few rules the configuration
  file accepts are read by the browser as such a host, as one with a
  superscript plus is; they match as before, and the bridge now reports itself
  degraded naming their positions.
- The extension sends no address with anything from its first `?` or `#` on
  (T70, specification revision 46). A tab can no longer be found by text
  there, though its title may hold the same. A reader view is sent as the
  address of the page it shows, and `view-source:` of a page whose address
  holds a password as that page without it; before, that one had no address.
  A title that reads as an address loses the same parts, or is sent as
  "New tab" when the address is an excluded page's. An excluded page's title
  is not sent with the address its tab moves on to.
- The signed 0.4.0 holds the build of commit 2e559a2; its SHA-256 is
  `eae9985613e6c1aeb785131aad93cc493fd8a9c604533d149a1d2dc2cf6da8ca`.
- The signed 0.3.1 holds the build of commit ba426a7; its SHA-256 is
  `ecebbeb5f93cf8080e8f8a36e9f506445fe633871a52b2a90b1ebd790f640c28`.
- The extension sends a loading tab as "New tab" rather than by its address
  (T58), leaves out a viewer of a page on an excluded host, and reports
  nothing while the configuration file is refused and it has had no good one
  (T63). The extension is 0.3.1.
- `extension/scripts/check-signed-addon.sh` compares a signed add-on with the
  build (T64). The signed 0.3.0 holds the build of commit 465fe62; its
  SHA-256 is
  `cf5d0c085be530f7c0cf40888e13809964c491bbfac9b8c0d5005ba6f01e07bf`.

## v0.2.0, 26 December 2026

Built against the protocol schema at protocol 0.3; its digest, and the author
gates outstanding, are in the repository's own CHANGELOG.md.

- The native host waits for a daemon that is not there yet, in place of
  ending and leaving the extension's timer to start it again (T48,
  specification revision 37). On macOS it connects as soon as the daemon is
  listening. The extension has its settings meanwhile. The wait is not
  logged; a port closed during it ends the host with the new category
  `extension_closed_before_daemon`. The extension is unchanged, so after an
  absence of more than 10 seconds its timer still decides, up to 60 seconds.
- On macOS the native host is told when the configuration file changes, in
  place of reading it every second; a look every 30 seconds stands behind
  that. Windows keeps its look each second (T48).
- Shared code: `tfii-client` can watch a file, on macOS
  (`directory_watch::next_file_change`).

## v0.1.0, 25 December 2026

The first tag. Built against the protocol schema at protocol 0.3; its digest,
and the author gates outstanding, are in the repository's own CHANGELOG.md.

- The extension's version is 0.2.0: it waits for the host's settings
  message (T28), which an extension of 0.1.0 does not understand, so a
  host of this version needs it.
- The extension's version is 0.3.0: each tab carries its index in its
  window as its `position` (protocol 0.3, T30, revision 29), kept current
  as tabs open, close, move, and are detached and attached, the tabs whose
  index shifts reported changed too; a tab left out leaves a gap. Positions
  are sent only once the daemon answered at 0.3 or later. The native host
  passes the field through after its codec checks it against the schema.
  A tab event that arrives after a resync has already read its result
  moves no other tab again. Update the native host with the daemon before
  installing extension 0.3.0: a native host from before T30 refuses the
  first snapshot that carries positions. The installer replaces both.
- The Firefox manifest declares `data_collection_permissions` with
  `browsingActivity` required, since open tabs' titles and URLs go to
  another program on the computer, so Firefox asks for consent at install
  (author decision of 19 December 2026, T30). That built-in consent needs
  Firefox 140, so `strict_min_version` is now 140.0, from 128.0. Chromium's
  manifest is unchanged.
- The extension and the native host on macOS, with manifests for Edge,
  Chrome and Firefox (WE8); Firefox found by its own folder on macOS (T8a).
- The host signed as `io.github.thescottbot.tfii-browser-native-host`, and
  registered and unregistered by the macOS installer (WE10).
- The native host started by its tests is stopped when a test fails (T21).
- The extension and the native host speak protocol 0.2 (T23).
- The bridge's settings come from the configuration file of section 15
  (T28, DB2 resolved): the native host reads `configuration.json` as it
  starts and again when its bytes change, keeps the last good settings when
  it is refused, also across hosts through `configuration.last-good.json`,
  and sends them to the extension in a `bridge.settings` message, version
  1.0; the extension reports nothing until it has them, re-judges every
  window and tab on a change, never drops the rules it holds for a refused
  file, treats a rule it cannot read as matching nothing while the others
  apply, and reports itself degraded while the file is refused.
