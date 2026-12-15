# Changelog: tfii

Per tag, as the engineering datum's Stage three asks: the protocol schema's
digest built against, every change to shared code since the previous tag,
and which author gates were cleared at which commit. The repository's own
CHANGELOG.md says what applies to every product.

## Unreleased

No tag yet.

- The command line client (WE6), `summon` (revision 20) and filtered `watch`
  (revision 22).
- Signed as `io.github.thescottbot.tfii`, an identifier awaiting the author,
  and installed by the macOS installer (WE10).
- The executable a test keeps running is stopped when the test fails (T21).
- On Windows, `focus` lends the foreground to the process of the Thing's
  provider before it sends `focus`, and sends it whatever lending gives
  (T23, WD23, through `shared/rust/tfii-foreground-lending`).
