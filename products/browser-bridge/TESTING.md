# Testing: browser-bridge

The extension, from the repository root after `pnpm install`, as the checks
stage `typescript`:

```sh
sh .githooks/checks.sh typescript
```

| Suite | What it covers |
|---|---|
| `extension/tests/browser-bridge.test.ts` | the hello, the snapshot, and tabs added, retitled, moved and closed, against a fake browser, with private windows left out |
| `extension/tests/identity-and-settings.test.ts` | each browser's identity, URL exclusion rules, and URLs sent for web schemes only |
| `extension/tests/focus-and-session.test.ts`, `extension/tests/extension-session.test.ts` | focus answers and the session the host decodes |
| `extension/tests/extension-manifests.test.ts` | each family's manifest: the ids the host allows, and only the `tabs` and `nativeMessaging` permissions |
| `extension/tests/generated-protocol.test.ts` | the generated protocol types and validators |

The host, from inside `native-host`:

```sh
cargo test --locked
```

| Suite | What it covers |
|---|---|
| `tests/contract_suite.rs` | the host passes the provider contract suite |
| `tests/caller_refusal.rs` | the host refuses to start for any other extension id; each host it starts is held in a `SpawnedChild`, so a failing assertion stops it too (T21) |
| `tests/relay_behaviour.rs` | the relay and its bounds |
| `tests/extension_output.rs` | every message the extension posts decodes with the Rust codec |
| unit tests in `src/registration.rs` | each manifest's place, and register and unregister, in a scratch home |

The macOS packaging tests also register and unregister the real host in a
temporary home folder (packaging/macos/README.md).

## Author gates

WE8: tabs from Firefox on the Mac, and from Edge, then Chrome and Firefox on
the Windows machine, found and focused by search, and a private window's tabs
absent (experiments 5 and 14).
