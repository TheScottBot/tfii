# Changelog: tfii-provider-macos-windows

Per tag, as the engineering datum's Stage three asks: the protocol schema's
digest built against, every change to shared code since the previous tag,
and which author gates were cleared at which commit. The repository's own
CHANGELOG.md says what applies to every product.

## Unreleased

- An application that has answered no read by the second resync is reported
  through the provider's status, by count and never by name (T89, specification
  revision 59).
- A focus's time runs from when its request arrives (T89).

## v0.3.2, 31 December 2026

Built against the protocol schema at protocol 0.3; its digest, and the author
gates outstanding, are in the repository's own CHANGELOG.md.

- The minimum macOS is 15, down from 27.2 (T82, specification revision 56).

## v0.3.1, 31 December 2026

Built against the protocol schema at protocol 0.3; its digest, and the author
gates outstanding, are in the repository's own CHANGELOG.md.

- From macOS 27.3 a person may allow applications one at a time (T84). Each one
  allowed works in full. Before, the first refusal was taken as the loss of the
  permission, and nothing was listed. Each other application is listed once, by
  its name, and comes to the front when chosen. The status says how many are
  refused, and an application allowed or refused while the provider runs is
  noticed within 15 seconds.
- New option `--ask-for-permission`, which the installed LaunchAgent passes:
  with no permission at all, the provider asks macOS once a run, so System
  Settings lists it. Without the option it never asks, as before.
- The status of a missing permission gives both names System Settings has for
  it. Shared code: `tfii-provider-support` names an application by itself.

## v0.3.0, 30 December 2026

Built against the protocol schema at protocol 0.3; its digest, and the author
gates outstanding, are in the repository's own CHANGELOG.md.

- A known browser's window is listed as the browser's name and "window", not by
  its title, which is the page in front and may be private or excluded (T57).
  The browser bridge alone gives page titles.
- More browsers are known, and LibreWolf's identifier is corrected.

## v0.2.0, 26 December 2026

Built against the protocol schema at protocol 0.3; its digest, and the author
gates outstanding, are in the repository's own CHANGELOG.md.

- Waits for the daemon itself at the start, woken when its socket is ready,
  in place of trying again after growing pauses (T41). A look every 5 seconds
  and the bound of 30 seconds stand behind that.
- A start that meets the daemon late, or is stopped while waiting, writes no
  line. A wait that ends with no daemon writes `provider_waiting_for_daemon`
  and `provider_daemon_wait_ended` together, at its end; the outcomes
  `connected` and `cancelled` are gone.
- The logic and the session read one clock, given to both, so tests move it
  by hand (T47). The provider behaves as before.
- Shared code: `tfii-client`, which now depends on `nix`, and
  `tfii-provider-support`.

## v0.1.0, 25 December 2026

The first tag. Built against the protocol schema at protocol 0.3; its digest,
and the author gates outstanding, are in the repository's own CHANGELOG.md.

- The window provider (WE7), and minimised windows published whatever their
  subrole (revision 24, T7a).
- Signed as `io.github.thescottbot.tfii-provider-macos-windows` and run by its
  own LaunchAgent (WE10).
- Waits for a daemon not yet listening at its start, with bounded backoff,
  instead of ending at once and waiting out `launchd`'s restart throttle
  (T10a). Uses the new `tfii_client::daemon_wait` in shared code.
- Run from its own app bundle, `tfii-provider-macos-windows.app`, with the
  interrobang icon; a grant made to the bare executable must be made again
  once (T10b).
- The structured lines, the counts, the change coalescer and `SessionEnd`
  come from the new shared crate `tfii-provider-support`, shared with the
  Windows provider, in place of this provider's own copies; the same lines,
  counts and coalescing (T22).
