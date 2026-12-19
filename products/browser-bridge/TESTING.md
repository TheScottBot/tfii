# Testing: browser-bridge

The extension, from the repository root after `pnpm install`, as the checks
stage `typescript`:

```sh
sh .githooks/checks.sh typescript
```

| Suite | What it covers |
|---|---|
| `extension/tests/browser-bridge.test.ts` | the hello, the snapshot, and tabs added, retitled, moved and closed, against a fake browser, with private windows left out; each tab's position kept equal to the fake browser's index through opening, closing, moving within a window, and detaching and attaching, also when the tab event arrives after a resync has already read its result, a gap for a tab never reported, no positions for a daemon at protocol 0.2, and a replaced tab moving no other |
| `extension/tests/identity-and-settings.test.ts` | each browser's identity, URL exclusion rules, and URLs sent for web schemes only |
| `extension/tests/focus-and-session.test.ts`, `extension/tests/extension-session.test.ts` | focus answers and the session the host decodes |
| `extension/tests/extension-manifests.test.ts` | each family's manifest: the ids the host allows, and only the `tabs` and `nativeMessaging` permissions; Firefox's declared `browsingActivity` collection and its minimum version, 140 |
| `extension/tests/generated-protocol.test.ts` | the generated protocol types and validators |
| `extension/tests/configuration-settings.test.ts` | the settings from the configuration file: nothing reported before they arrive, the defaults after the wait for a host that sends none, a change re-judging every window and tab, a refused file shown as degraded and never replacing the rules held, a rule the browser cannot read matching nothing while the rest apply, the defaults never indexing private windows, the settings message read strictly, and the format's host rule pattern judged in a JavaScript engine against `shared/configuration/examples/host-rules.json` |

The host, from inside `native-host`:

```sh
cargo test --locked
```

| Suite | What it covers |
|---|---|
| `tests/contract_suite.rs` | the host passes the provider contract suite |
| `tests/caller_refusal.rs` | the host refuses to start for any other extension id; each host it starts is held in a `SpawnedChild`, so a failing assertion stops it too (T21) |
| `tests/relay_behaviour.rs` | the relay and its bounds, a tab's position passed through unchanged and one the schema refuses ending the relay |
| `tests/extension_output.rs` | every message the extension posts decodes with the Rust codec |
| `tests/configuration_settings.rs` | the configuration file read at the start and on each change, a refused change keeping the last good settings and logged once without a rule's text, an edit keeping the length and times still read, the last good copy applied by a new host, a gone file dropped only at the second look and a link to nothing counted as gone, and the settings sent to the extension first, before a welcome already waiting, and on each change; every file in a temporary folder |
| unit tests in `src/registration.rs` | each manifest's place, and register and unregister, in a scratch home |

The macOS packaging tests also register and unregister the real host in a
temporary home folder (packaging/macos/README.md).

## Updating to extension 0.3.0

Update the native host with the daemon before installing extension 0.3.0:
a native host from before T30 refuses the first snapshot that carries tab
positions, so the extension's session ends at once. The macOS installer
replaces the host and the daemon together. Firefox 140 or later is needed.

## Author gates

WE8: tabs from Firefox on the Mac, and from Edge, then Chrome and Firefox on
the Windows machine, found and focused by search, and a private window's tabs
absent (experiments 5 and 14).
