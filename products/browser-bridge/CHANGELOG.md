# Changelog: browser-bridge

Per tag, as the engineering datum's Stage three asks: the protocol schema's
digest built against, every change to shared code since the previous tag,
and which author gates were cleared at which commit. The repository's own
CHANGELOG.md says what applies to every product.

## Unreleased

No tag yet.

- The extension's version is 0.2.0: it waits for the host's settings
  message (T28), which an extension of 0.1.0 does not understand, so a
  host of this version needs it.
- The extension and the native host on macOS, with manifests for Edge,
  Chrome and Firefox (WE8); Firefox found by its own folder on macOS (T8a).
- The host signed as `io.github.thescottbot.tfii-browser-native-host`, and
  registered and unregistered by the macOS installer (WE10).
- The native host started by its tests is stopped when a test fails (T21).
- The extension and the native host speak protocol 0.2 (T23).
- The bridge's settings come from the configuration file of section 15
  (T28, DB2 resolved): the native host reads `configuration.json` as it
  starts and again when its bytes change, keeps the last good settings when
  it is refused, also across hosts through `configuration.last-good.json`,
  and sends them to the extension in a `bridge.settings` message, version
  1.0; the extension reports nothing until it has them, re-judges every
  window and tab on a change, never drops the rules it holds for a refused
  file, treats a rule it cannot read as matching nothing while the others
  apply, and reports itself degraded while the file is refused.
