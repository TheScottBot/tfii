# Changelog: shared

Per tag, as the engineering datum's Stage three asks: the protocol schema's
digest built against, every change to shared code since the previous tag,
and which author gates were cleared at which commit. The repository's own
CHANGELOG.md says what applies to every product.

## Unreleased

No tag yet.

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
