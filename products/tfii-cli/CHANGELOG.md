# Changelog: tfii

Per tag, as the engineering datum's Stage three asks: the protocol schema's
digest built against, every change to shared code since the previous tag,
and which author gates were cleared at which commit. The repository's own
CHANGELOG.md says what applies to every product.

## Unreleased

- `tfii focus` exits with what became of the focus even when its output has
  been closed (T89, specification
  revision 59).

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

- It refuses a daemon that belongs to another user, with `server_user_mismatch`,
  on macOS as on Windows, where the owner of the pipe is now checked too.

## v0.2.0, 26 December 2026

Built against the protocol schema at protocol 0.3; its digest, and the author
gates outstanding, are in the repository's own CHANGELOG.md.

No change of its own.

## v0.1.0, 25 December 2026

The first tag. Built against the protocol schema at protocol 0.3; its digest,
and the author gates outstanding, are in the repository's own CHANGELOG.md.

- The command line client (WE6), `summon` (revision 20) and filtered `watch`
  (revision 22).
- Signed as `io.github.thescottbot.tfii`, an identifier awaiting the author,
  and installed by the macOS installer (WE10).
- The executable a test keeps running is stopped when the test fails (T21).
- On Windows, `focus` lends the foreground to the process of the Thing's
  provider before it sends `focus`, and sends it whatever lending gives
  (T23, WD23, through `shared/rust/tfii-foreground-lending`).
