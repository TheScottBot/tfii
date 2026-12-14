# browser-bridge

The browser bridge (section 10, WE8): a WebExtension for Chromium browsers
and Firefox, in TypeScript, and a native messaging host in Rust. The
extension mirrors each browser's windows and tabs, leaving out private
windows, and focuses a tab when asked; the host, which the browser starts
when the extension connects, relays between the extension and the daemon as
the provider `browser-bridge`. It is the only source of browser tabs, on
both platforms (WD22).

- `extension/`: the extension, with `tabs` and `nativeMessaging` permissions
  only, and every protocol type generated from `shared/protocol`.
- `native-host/`: the host, `tfii-browser-native-host`.
- `bridge-values.json`: the values both share, such as the extension ids and
  the host's name, written once.

## Building

The extension, from the repository root after `pnpm install`:

```sh
sh .githooks/checks.sh typescript
```

which compiles, lints, tests and writes `extension/build/firefox` and
`extension/build/chromium`, each ready to load. The host, from inside
`native-host`:

```sh
cargo build --locked --release
```

## Installing

`packaging/macos/install.sh` installs the host and runs
`tfii-browser-native-host register`, which writes a manifest for each
supported browser present on the machine, naming the installed host;
`uninstall.sh` runs `unregister`. The extension is installed by hand
(WD14): in a Chromium browser, load `extension/build/chromium` as an
unpacked extension; regular Firefox keeps only a signed extension (WF4), so
it needs a signed build of `extension/build/firefox`.

## Where it came from

Written for WE8, with Firefox's presence on macOS corrected by T8a. The Plan
stage record is `docs/evaluation/ACTUAL_CONTRACT_EVALUATION.md`; departures
are in `IMPLEMENTATION_DEVIATIONS.md`.
