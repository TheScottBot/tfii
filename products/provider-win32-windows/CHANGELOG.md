# Changelog: tfii-provider-win32-windows

Per tag, as the engineering datum's Stage three asks: the protocol schema's
digest built against, every change to shared code since the previous tag,
and which author gates were cleared at which commit. The repository's own
CHANGELOG.md says what applies to every product.

## Unreleased

- A focus's time runs from when its request arrives, so one that waited past
  it is never carried out after it was answered as timed out. Requests dropped
  before they could be taken are counted in the log (T89, specification
  revision 59).
- Programs whose windows cannot be listed are reported through the provider's
  status, by count and never by name, and are listed from the next resync once
  they can be read (T89).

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

- A known browser's window is listed as the browser's name and "window", not by
  its title, which is the page in front and may be private or excluded (T57).
  The browser bridge alone gives page titles.
- More browsers are known.

## v0.2.0, 26 December 2026

Built against the protocol schema at protocol 0.3; its digest, and the author
gates outstanding, are in the repository's own CHANGELOG.md.

- A start that meets the daemon late, or is stopped while waiting, writes no
  line. A wait that ends with no daemon writes `provider_waiting_for_daemon`
  and `provider_daemon_wait_ended` together, at its end; the outcomes
  `connected` and `cancelled` are gone (T41). How it waits is unchanged.
- The session reads the time from the runtime whose timers it waits on, so
  tests hold both at once (T47). The provider behaves as before.
- Shared code: `tfii-client` and `tfii-provider-support`.

## v0.1.0, 25 December 2026

The first tag. Built against the protocol schema at protocol 0.3; its digest,
and the author gates outstanding, are in the repository's own CHANGELOG.md.

- A placeholder executable (WE1).
- The window provider (WE11, T11): enumeration with `EnumWindows`, an out of
  context `SetWinEventHook` with a 30 second resync, per window coalescing,
  section 9's publishing rule of revision 27, tfii's own windows included,
  focus confirmed by looking within 300 milliseconds, a window the target
  owns in front counting as focused, the elevated mark read at
  publication, and the `elevated_target` and `foreground_refused`
  failures. No change to shared
  code; `Cargo.lock` gains this crate's dependencies.
- The structured lines, the counts, the coalescing rule and `SessionEnd`
  come from the new shared crate `tfii-provider-support`, shared with the
  macOS provider, in place of this provider's own copies; the same lines,
  counts and coalescing, a due batch still in handle order (T22).
