# Changelog

Per tag, as the engineering datum's Stage three asks: the contract digest
built against, every change to shared code since the previous tag, and which
author gates were cleared at which commit. Each product's CHANGELOG.md holds
its own entries.

## Unreleased

- tfii follows version 3.1 of the engineering datum, from version 2 (T87,
  specification revision 57). Nothing in the programs changes. Miri and the fuzz
  targets run on every push, the git hooks' rules are tested, and a missing
  required document fails the checks.
- Dependabot can update the protocol's fuzz target: `tfii-protocol` names its
  workspace.

## v0.3.2, 31 December 2026

Built against the protocol schema at protocol 0.3, unchanged since v0.1.0. Its
SHA-256 is still
`9f2ac3f500707892a257dd14b14c7d515cfd1ba6411649ea0179f66e68479f0a`. The
browser extension is still 0.5.0.

- The README shows tfii at work, with invented windows and tabs. `mise run demo`
  makes the picture again (T86).
- tfii needs macOS 15 or later, down from 27.2 (T82, specification revision 56).
  CI runs its tests on macOS 15 and 26, and starts the built release there.
  Before 27.2 it is unverified: nobody has used it there by hand.
- `tfii-setup` opens the panel when it is done. An upgrade closes the panel to
  replace it, and left it closed, so tfii seemed to have stopped (T85).
- Author gates: none cleared since v0.3.1. Outstanding: the window provider with
  only some apps chosen, the permission window on a real Mac (T84), and any use
  by hand before macOS 27.2 (T82).

## v0.3.1, 31 December 2026

Built against the protocol schema at protocol 0.3, unchanged since v0.1.0. Its
SHA-256 is still
`9f2ac3f500707892a257dd14b14c7d515cfd1ba6411649ea0179f66e68479f0a`. The
browser extension is still 0.5.0.

- The panel is never given what you type in other applications, and from macOS
  27.3 it needs no permission (T84, specification revision 54). There you can
  remove its entry under Accessibility in System Settings, but keep the window
  provider's. **Before macOS 27.3 keep both**: the double tap still needs the
  panel's entry, and the panel says so while it is missing
  ([docs/TROUBLESHOOTING.md](docs/TROUBLESHOOTING.md)).
- On macOS the panel explains the permission before macOS's red warnings, once by
  itself and then from "Choose what tfii can see…" in its menu, and its button
  opens the right page of System Settings. That page is the one thing tfii ever
  opens (T84, specification revision 55).
- tfii can be packaged for Homebrew, for people without Rust, Xcode, Node.js or
  mise (T81): `mise run release:package` makes the archive and the formula from
  a signed release, and `tfii-setup` and `tfii-remove` install and remove it.
  v0.3.1 is the first release published this way. Shared code: the new crate
  `tfii-licence-notices`, which writes the licences of the crates in the
  programs.
- On macOS, no program of a release holds a path of the folders it was built in,
  so none names whoever built it.
- A repository check refuses a real person's home folder in any file (T83).
- On macOS 27.3 and later, tfii works when you allow it only some apps: it lists
  the windows of those, and each other app by its name, and says how many it
  cannot see. The window provider now asks macOS for its permission when it has
  none, so System Settings lists it and you need not find its file (T84,
  specification revision 53).
- Author gates cleared on macOS 27.3.1, at commit 9a40b13: with the panel's entry
  removed and the panel restarted, the double tap summons it. Outstanding: the
  window provider with only some apps chosen, the permission window on a real
  Mac, and the double tap before macOS 27.3 (T84).

## v0.3.0, 30 December 2026

Built against the protocol schema at protocol 0.3, unchanged since v0.1.0. Its
SHA-256 is still
`9f2ac3f500707892a257dd14b14c7d515cfd1ba6411649ea0179f66e68479f0a`. The
browser extension is 0.5.0.

- On macOS, tfii signed with a certificate knows its own programs: the daemon
  takes tabs and windows only from the programs tfii signs for them, and the
  browser's native host runs only for Edge, Chrome or Firefox as their vendors
  sign them (T78, specification revision 51). **Any other browser now has to be
  added before tfii is built**: `mise run browser:add` guides you through it,
  and `mise run refresh` brings it in. A build without a certificate
  is as it was. Shared code: the new crate `tfii-program-identity`.
- More than a bound may be held only while a provider replaces its Things, and
  all of its sessions have 2 seconds between them for that (T77 and T79,
  specification revisions 50 and 52).
- The drawn panel shapes text with `harfrust`, in place of `rustybuzz`, which
  is archived (T52). Shared code: the drawn panel's renderer; its C ABI is
  unchanged, and `unreadable_fallback_fonts` now also counts a font that
  failed to shape text it has the characters of.
- The drawn panel draws text that was blank on macOS 27, and reads fonts with
  `harfrust` too, in place of `ttf-parser`, which is unmaintained (T53).
  Shared code: the drawn panel's renderer. Its C ABI is unchanged, but
  `missing_glyphs` now counts a character no font can draw, even if one has
  it, and `undrawable_glyphs` any glyph that should be seen and is not.
- Security: the fixes of a review of the whole (T56 to T64), the main ones
  being that macOS releases are signed with the hardened runtime, a browser's
  window is listed without its page's title, a tab still loading is sent
  without its address, and clients refuse a daemon that is another user's.
  Every document that says what tfii keeps, sends and trusts is corrected.
- A browser tab's address is listed without its `?` or `#` and anything after
  them, so a tab is no longer found by text there (T70, specification revision
  46).
- The browser extension, from 0.4.0, holds excluded hosts and the private window
  choice itself, on an options page, and the configuration file can only leave
  out more (T71, specification revision 47). **Private windows turned on in
  the file must now be turned on in the extension as well.**
- The browser extension, now 0.5.0, has a choice on its options page of how much
  of each tab it shares: everything, as before and by default; the title and the
  site; or the title alone (T76, specification revision 48). The page is drawn in
  the Thyme theme.
- `mise run signing:setup` makes a self signed certificate for tfii in a keychain
  of its own, and macOS builds sign with it when it is there and no identity is
  named (T75). Builds without it sign as before.
- mise has tasks for signing the Firefox add-on, for one stage of the checks,
  for installing the git hooks and for seeing what uninstalling would do (T73).
- The nightly workflow fails for a crate that is vulnerable, unsound, yanked
  or marked unmaintained in the RustSec advisories (T55).

## v0.2.0, 26 December 2026

Built against the protocol schema at protocol 0.3, unchanged since v0.1.0. Its
SHA-256 is still
`9f2ac3f500707892a257dd14b14c7d515cfd1ba6411649ea0179f66e68479f0a`. The
browser extension is still 0.3.0.

- A browser tab's neighbours have a line of their own in the panels (T33,
  specification revision 32). Shared code: the drawn panel's renderer and its
  C ABI take a row's neighbour line. The protocol schema and the browser
  extension are unchanged.
- Rows in the panels are as tall as their own lines, with one equal gap
  between them (T37, specification revision 33). Shared code: the renderer,
  its C ABI's report, and the built in themes' `row_pitch` and
  `visible_rows`.
- The macOS window provider waits for the daemon to be ready, not for a time,
  and a normal start writes nothing about it (T41). Shared code:
  `tfii-client`, with `nix` as a new dependency on macOS,
  `tfii-provider-support` and the provider contract suite's double. The
  uninstaller also removes `tfiid.new`.
- `mise.toml` gives one command for each everyday job on macOS, such as
  `mise run refresh` to build, install and restart (T42).
- Dependabot proposes dependency updates once a month, and security fixes at
  once (T43).
- Vulnerabilities are reported through GitHub's private form, and the
  workflows name each action by its exact commit. GitHub scans the code
  for security bugs (T44).
- Built with Rust 1.101.0, .NET SDK 11.0.101, tokio 1.54.2 and, on Windows,
  windows-sys 0.101.0 (T45).
- `LICENSE` holds the MIT licence alone. Files from elsewhere are listed in
  `THIRD_PARTY_NOTICES.md`, now with the Unicode data as well (T50).
- The macOS panel waits for the daemon in the same way as the window provider
  (T46, specification revision 36). No shared code changes.
- The browser bridge's native host waits for the daemon in the same way, and
  on macOS is told when the configuration file changes (T48, specification
  revision 37). Shared code: `tfii-client`. The browser extension is
  unchanged.
- The macOS panel reads its Accessibility permission when macOS tells that
  some application's entry in that list has changed, in place of every 5
  seconds. The notification is not documented, so a look every 30 seconds
  stands behind it (T51). No shared code changes.
- The tests wait for the thing itself or for a clock moved by hand, not for
  fixed times (T47, T51).
- Continuous integration takes about 5 minutes, from 10 to 12, on fewer Macs,
  and runs the Rust tests side by side with `cargo-nextest` (T49).

No author gate is cleared in full at this tag; TESTING.md lists those
outstanding. The Windows panel has no window yet (T12b), and Windows has no
installer (T13).

## v0.1.0, 25 December 2026

The first tag, so it covers every change to shared code so far. Built
against the protocol schema in `shared/protocol/tfii-protocol.schema.json`,
frozen at WE5 on 13 December 2026 (spec revision 23) with two additive
changes since, now protocol 0.3 (revision 29). Its SHA-256 is
`9f2ac3f500707892a257dd14b14c7d515cfd1ba6411649ea0179f66e68479f0a`.
The browser extension is 0.3.0.

- The workspace, repository checks and continuous integration (WE1).
- The protocol schema, its generated Rust, Swift and TypeScript types and
  the bounded codec (WE2).
- The registry and search (WE3, WE4), the daemon's socket server, the client
  library and the provider contract suite (WE5), with filtered subscriptions
  (revision 22).
- The command line client (WE6), the macOS window provider (WE7), the browser
  bridge (WE8), the macOS panel (WE9) and the drawn panel (WE14).
- macOS packaging: the release build, signing per WD12, the LaunchAgents, an
  installer and uninstaller, and these documents (WE10).
- A wait for the daemon in the client library, `tfii_client::daemon_wait`
  (`wait_for_daemon`, `connect_waiting` and their reporting forms), which a
  provider uses to retry a missing or refused socket with bounded backoff
  (T10a), and `DaemonDouble::endpoint_in` in the provider contract suite.
- An interrobang app icon for the panel and for the daemon and the window
  provider, which now run from app bundles of their own so System Settings
  shows the icon beside them; the provider's Accessibility grant must be
  made again once after upgrading (T10b, deviation DM2 in
  `packaging/macos`).
- Test runs leave nothing behind: every child a Rust test starts is stopped
  when the test fails, the packaging tests end on a signal, the panel's
  interface tests show nothing on the screen, and the checks stop and fail a
  test stage that leaves a process running from its build folders (T21).

- The configuration file `configuration.json`, holding the browser bridge's
  settings (T28), and variation selectors kept only where Unicode registers
  them (T29).
- A browser tab's place and neighbours in its context line (T30 to T32,
  protocol 0.3).

No author gate is cleared in full at this tag; TESTING.md lists those
outstanding. Part of WE10's was seen with a build of 16 December 2026, from
before this tag: a restart after which the daemon, the window provider and
the panel started at login. The Windows panel has no window yet (T12b), and
Windows has no installer (T13).
