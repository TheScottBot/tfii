# Changelog: tfiid

Per tag, as the engineering datum's Stage three asks: the protocol schema's
digest built against, every change to shared code since the previous tag,
and which author gates were cleared at which commit. The repository's own
CHANGELOG.md says what applies to every product.

## Unreleased

No tag yet.

- The registry (WE3), search (WE4) and the socket server with peer checks,
  sessions and the owned provider table (WE5), with filtered subscriptions
  (revision 22).
- Tests that the daemon opens no network listener and writes no Thing data
  (WE10).
- Run from its own app bundle, `tfiid.app`, with the interrobang icon
  (T10b). Login Items still shows a generic icon, as it takes one only from
  a parent app (T10c, decided against).
- The daemon and the probes' child test binaries started by tests are
  stopped when a test fails (T21).
- Protocol 0.2: each session in the `providers` result carries the process
  id its transport read, Windows only, and only for a consumer that
  negotiated 0.2 (T23, WD23).
