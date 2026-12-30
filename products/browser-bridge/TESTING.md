# Testing: browser-bridge

The extension, from the repository root after `pnpm install`, as the checks
stage `typescript`:

```sh
sh .githooks/checks.sh typescript
```

| Suite | What it covers |
|---|---|
| `extension/tests/browser-bridge.test.ts` | the hello, the snapshot, and tabs added, retitled, moved and closed, against a fake browser, with private windows left out; each tab's position kept equal to the fake browser's index through opening, closing, moving within a window, and detaching and attaching, also when the tab event arrives after a resync has already read its result, a gap for a tab never reported, no positions for a daemon at protocol 0.2, a replaced tab moving no other, a tab moving only within its query sending nothing, a title that reads as an address cut as an address is, or not sent when it names an excluded page, any other left alone, and an excluded page's title not sent with the next address (T70) |
| `extension/tests/identity-and-settings.test.ts` | each browser's identity, URL exclusion rules, URLs sent for web schemes only, and every form of URL cut before its `?` or `#` once it is judged whole (T70), and a rule of the file naming an unlikely host still matching it |
| `extension/tests/focus-and-session.test.ts`, `extension/tests/extension-session.test.ts` | focus answers and the session the host decodes |
| `extension/tests/extension-manifests.test.ts` | each family's manifest: the ids the host allows, and only the `tabs`, `nativeMessaging` and `storage` permissions, and the options page; Firefox's declared `browsingActivity` collection and its minimum version, 140 |
| `extension/tests/assembled-extension.test.ts` | each family's folder, assembled as the build does in a scratch folder: its manifest, the options page, and every script the page and the modules name |
| `extension/tests/generated-protocol.test.ts` | the generated protocol types and validators |
| `extension/tests/configuration-settings.test.ts` | the settings from the configuration file: nothing reported before they arrive, the defaults after the wait for a host that sends none, a change re-judging every window and tab, a refused file shown as degraded and never replacing the rules held, a rule the browser cannot read matching nothing while the rest apply, the defaults never indexing private windows, the settings message read strictly, and the format's host rule pattern judged in a JavaScript engine against `shared/configuration/examples/host-rules.json` |
| `extension/tests/extension-settings.test.ts` | the extension's own settings (T71): a host left out when either names it, private windows only when both allow them, no message of the host loosening either, nothing reported before the storage answers, settings that cannot be read reporting nothing but the problem and no rule's text, a change sent as it is heard, the hosts typed on the options page read by the bridge's own rule, and only the extension's own pages told the file's |
| `extension/tests/sharing.test.ts` | how much of each tab is shared (T76): with nothing chosen, and with the settings 0.4.0 stored, the snapshot byte for byte the one recorded from the build of commit c93413b in `fixtures/sharing-everything.json`; each form of address as its site alone; exclusion judged the same whatever is shared; titles that are addresses cut, and names that only look like one kept; a changed choice sent as it is heard |
| `extension/tests/options-form.test.ts` | the options page on a stand in for its document (T71): what it saves, refuses, shows of the file and copies, that it never writes over settings it could not read or that changed elsewhere, whether or not a change was heard, keeps what is typed during a save, saves and shows the sharing choice, asks for it when the saved settings were damaged, keeps the saved one when copying (T76), and, read from `pages/options.html`, that every element is there and labelled, with no inline or remote script or style. How the page looks in a browser is not tested |

The host, from inside `native-host`:

```sh
cargo test --locked
```

| Suite | What it covers |
|---|---|
| `tests/contract_suite.rs` | the host passes the provider contract suite |
| unit tests in `src/browser_program.rs` | which programs may start a signed host, on facts given by a double: every channel of each browser, the other family, a shell, a parent gone or changed, an added browser accepted exactly as added, and that an unsigned host asks nothing; `src/added_browsers.rs`: the form of the list, and everything that could change what macOS is asked refused. A signed host refusing a shell is tested by `packaging/macos/tests/test-packaging.sh` |
| `tests/caller_refusal.rs` | the host refuses to start for any other extension id, and has not connected to the daemon when it ends; a host that goes on running is held in a `SpawnedChild`, so a failing assertion stops it too (T21) |
| `tests/waiting_for_the_daemon.rs` | on macOS, the built host over a real socket in a scratch home: a daemon that starts after the host is met and nothing is logged of the wait, the port closed while it waits ends it, a restarted daemon is met by the next host, and a socket the user may not reach is reported; and, with the clock standing still, the relay woken by the daemon itself and by no look on a timer (T48) |
| `tests/relay_behaviour.rs` | the relay and its bounds, a tab's position passed through unchanged and one the schema refuses ending the relay; and, before the daemon is there, the settings sent, the hello held whole and in order, the same refusals, the bound on what is held, and the port closing (T48). The welcome deadline is reached by moving the clock |
| `tests/extension_output.rs` | every message the extension posts decodes with the Rust codec |
| `tests/configuration_settings.rs` | the configuration file read at the start and on each change, a refused change keeping the last good settings and logged once without a rule's text, an edit keeping the length and times still read, the last good copy applied by a new host, a gone file dropped only after a second and a link to nothing counted as gone, the copy left untouched by an unchanged file, and the settings sent to the extension first, before a welcome already waiting, and on each change; every file in a temporary folder |
| `tests/configuration_watching.rs` | the file watched on the disk: an edit in place, a save by renaming, a folder not there yet, a file behind a link, a file removed, and a change made between a look and the wait; on macOS no slow look can explain a pass (T48) |
| unit tests in `src/configuration_watch.rs` | when the looks fall, on a clock moved by hand: after a change has settled, once a second while changes go on, slowly when nothing is told, and a second after the file is found gone; and the times the host ships with (T48) |
| unit tests in `src/registration.rs` | each manifest's place, and register and unregister, in a scratch home |

What ends a watch on a file, and that it leaves no descriptor open, is tested
in `tfii-client` (`tests/file_changes.rs`, `tests/file_change_descriptors.rs`).
A pass never depends on a time: the 30 second backstop only ends a broken
test (the repository's TESTING.md). The extension's tests have a clock of
their own and wait for no real time.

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
