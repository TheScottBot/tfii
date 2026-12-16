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
- The Windows experiment kit's rerun (`-Rerun`) of experiments 9, 10, 12
  and 13, kit version 1.1.0: windows on another virtual desktop and Store
  application frames, event reliability for published windows only, focus
  granted by a foreground consumer with `AllowSetForegroundWindow`, Right
  Shift rounds, a yes or no per chord, a window summoned by a hot key and
  by a double tap, and a task repeating every minute; system window class
  names kept by the redaction (E3).
- Protocol 0.2: an optional `process_id` on each session of the `providers`
  result, with the Rust, Swift and TypeScript types regenerated (T23, WD23).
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
