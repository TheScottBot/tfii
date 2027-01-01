# Changelog: tfiid

Per tag, as the engineering datum's Stage three asks: the protocol schema's
digest built against, every change to shared code since the previous tag,
and which author gates were cleared at which commit. The repository's own
CHANGELOG.md says what applies to every product.

## Unreleased

- Search ignores invisible format characters in every field and in the query
  (T89, specification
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

- On macOS, a daemon signed with a certificate accepts a provider only from the
  program tfii signs for its id (T78, specification revision 51). Others are
  refused with `role_not_permitted` and counted as
  `provider_program_unrecognised` or `provider_program_replaced`. A daemon
  without a certificate is as before, and `daemon_started` says which in
  `provider_programs`.
- The sessions of a provider id have 2 seconds between them to replace the
  Things they hold, which is when more than a bound may be held; past it the
  session is ended, counted as `replacement_never_finished` (T77 and T79,
  specification revisions 50 and 52).

## v0.2.0, 26 December 2026

Built against the protocol schema at protocol 0.3; its digest, and the author
gates outstanding, are in the repository's own CHANGELOG.md.

- A positioned Thing's context line gives its place as `24 of 52` again, and
  its 64 characters are for the neighbours' part alone, from the first arrow
  to the end, so their titles are cut far less: `Firefox · Browser tab 24 of
  52 · ← Icons: The Front Buttons · → Your Repositories` (T33, specification
  revision 32). The protocol is unchanged.
- On macOS the socket is made as `tfiid.new` and renamed to `tfiid.sock` once
  it is listening, so its name never refuses a client while the daemon
  starts, and a stale socket is replaced in one step (T41). Anything but the
  user's own socket at either name stops the daemon, as `socket_path_taken`.
- The library tells whoever asks of each change to its state, and how many
  connections are open, so tests wait for a change in place of looking every
  few milliseconds (T47). The daemon behaves as before.

## v0.1.0, 25 December 2026

The first tag. Built against the protocol schema at protocol 0.3; its digest,
and the author gates outstanding, are in the repository's own CHANGELOG.md.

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
- Protocol 0.3: a Thing may carry a `position` among its siblings. A
  positioned Thing with a parent gets the context line application, kind,
  `left:` and `right:` with its nearest held siblings' titles, in place of
  its parents'; Things without a position keep their line. The position is
  sent only to a consumer that negotiated 0.3 (T30, revision 29).
- A positioned Thing's context line also gives its place after the kind,
  `Browser tab 25 of 63`: its rank among the siblings the daemon holds, out
  of how many it holds, never the raw position. A Thing with no siblings
  shows none (T31, revision 30).
- A positioned Thing's context line is shorter: the place is written
  `25/63`, the neighbours are marked `←` and `→` in place of `left:` and
  `right:`, and the line aims at 64 characters, the neighbours' titles
  sharing what the rest leaves, at least 8 each (T32, revision 31).
