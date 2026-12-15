# Changelog: browser-bridge

Per tag, as the engineering datum's Stage three asks: the protocol schema's
digest built against, every change to shared code since the previous tag,
and which author gates were cleared at which commit. The repository's own
CHANGELOG.md says what applies to every product.

## Unreleased

No tag yet.

- The extension and the native host on macOS, with manifests for Edge,
  Chrome and Firefox (WE8); Firefox found by its own folder on macOS (T8a).
- The host signed as `io.github.thescottbot.tfii-browser-native-host`, and
  registered and unregistered by the macOS installer (WE10).
- The native host started by its tests is stopped when a test fails (T21).
- The extension and the native host speak protocol 0.2 (T23).
