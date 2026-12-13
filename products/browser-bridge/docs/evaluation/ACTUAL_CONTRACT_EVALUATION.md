# Actual contract evaluation: browser-bridge

The Plan stage record for the extension and native host. Shared facts are in
`shared/docs/evaluation/ACTUAL_CONTRACT_EVALUATION.md`; the full browser reading
is `shared/docs/evaluation/reading/browsers.md`.

## Items this product owns

| Item | Where read or run | State on 10 December 2026 |
|---|---|---|
| Manifest locations and keys (Appendix A) | Shared record, section 6 | Read from documentation and source; one file per browser |
| Host parent process as anchor (section 10) | Shared record, section 6 | Read from source: the browser's main process in Chromium and Firefox |
| Concurrent hosts per browser | Shared record, section 6 | Read from source: one host per connection |
| Framing and size bounds | Shared record, section 6 | Read: 1 MiB both directions is the safe bound |
| Permissions and private windows (section 10) | Shared record, section 6 | Read: `tabs` and `nativeMessaging`; `spanning` mode |
| Focus brings the browser forward (Appendix A) | Shared record, section 6, finding WF8 | Read from source; experiment 5 decides |
| Firefox signing and extension ids (WD14) | Shared record, section 6 | Read |
| Experiment 5 | Shared record, section 8 | Not done: Chrome and Edge are not installed |

## Records made when WE8 started

Recorded 13 December 2026, for the coordinator and the author.

**Browser API types.** No type package is added. The shared record (section
18) left the browser API type definitions for their own record. The
extension declares by hand only the part of the WebExtension API it calls
(`extension/src/browser-api.ts`: tab and window events, `tabs.get`,
`tabs.update`, `windows.getAll`, `windows.update`, `runtime.connectNative`,
`runtime.getPlatformInfo` and Firefox's `runtime.getBrowserInfo`), and the
few globals both background kinds share (`extension/src/platform-globals.d.ts`).
The tests declare the parts of `node:test`, `node:assert/strict`,
`node:crypto`, `node:buffer` and `node:fs` they use
(`extension/tests/node-modules.d.ts`). Reasons: the approval prefers no
further packages; a hand declaration is small, and keeps the extension from
calling anything outside it, such as page content, which section 10 forbids;
and the fake browser in the tests implements exactly that interface. These are
the browser's and Node's types, not the protocol's: every protocol type, bound
and validator is generated from `shared/protocol`
(`extension/scripts/generate.mjs`), and the generated drift check covers them.
The cost: a change in the browsers' API is not caught by a type package's
update, only by loading the extension (the author's gates).

**`eslint` 10.16.0, MIT.** `typescript-eslint` 8.75.0 needs `eslint` as a peer
dependency and does nothing without it, so it is added to the root
`package.json` at the version the shared reading recorded. It was not named in
the approval of 12 December 2026; the author approved it on 13 December 2026.

**The Chromium key.** The Chromium manifest carries a public key so the
extension's id is the same on every machine and the native host's manifest
can name it (`bridge-values.json`). The key pair was made with `openssl` for
this purpose and the private key deleted at once: the extension is loaded
unpacked, so nothing needs to sign it. A store listing would bring its own
key, and with it a new id in `bridge-values.json`.
