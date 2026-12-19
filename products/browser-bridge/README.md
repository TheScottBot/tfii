# browser-bridge

The browser bridge (section 10, WE8): a WebExtension for Chromium browsers
and Firefox, in TypeScript, and a native messaging host in Rust. The
extension mirrors each browser's windows and tabs, leaving out private
windows and excluded hosts as the configuration file says, and focuses a
tab when asked; the host, which the browser starts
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
it needs a signed build of `extension/build/firefox`, and Firefox 140 or
later, which asks at install for consent to the browsing activity the
extension declares (PRIVACY.md). Update the native host and the daemon
together, before extension 0.3.0: a host from before it refuses the first
snapshot that carries tab positions.

## Configuration

The bridge's two settings come from the configuration file of section 15,
`configuration.json` in the `tfii` folder (`shared/configuration/README.md`):

```json
{
  "format_version": 1,
  "browser": {
    "index_private_windows": false,
    "excluded_url_hosts": ["bank.example"]
  }
}
```

Private windows are left out unless `index_private_windows` is `true`, and a
tab whose host is a rule, or a subdomain of one, is never reported. The
native host reads the file as it starts, then reads it again once a second
and applies it when its bytes differ from the last read. A file found gone
is taken as gone only at the second look in a row that finds it so. It sends
the settings to the extension in a message of its own on the native port:

```json
{"jsonrpc": "2.0", "method": "bridge.settings", "params": {
  "version": {"major": 1, "minor": 0},
  "index_private_windows": false,
  "excluded_url_hosts": ["bank.example"]}}
```

The method and version are in `bridge-values.json`. The extension refuses a
major version it does not read. While the file is refused, the message also
holds `configuration_problem`, the reason, which names a rule by its
position and never by its text; the settings beside it are the last good
ones, from this host or from `configuration.last-good.json`, and are left
out when there are none. A rule the format accepts but the browser cannot
read as a host matches nothing, every other rule still applies, and the
bridge reports itself degraded naming that rule's position.

The extension reports nothing in a session until that session's settings
arrive, so an excluded tab or a private window is never sent before the
rules. A host that sends none within 2 seconds, one from before the file
existed, leaves the last settings the extension has had, the defaults if
none. A change of settings re-judges every window and tab at once: newly
excluded tabs are removed and newly allowed ones added. A refused file
leaves the last good settings in force: the extension never replaces the
rules it holds because a message carries `configuration_problem`, so a new
host whose file is broken keeps the rules an earlier one sent, and the
bridge reports itself degraded, reason `other`, with the reason as
the detail, so `tfii providers` shows it; the host logs it once per change
of the file, as `native_host_configuration_refused` with its category, field
and a rule's position.

## Where it came from

Written for WE8, with Firefox's presence on macOS corrected by T8a. The Plan
stage record is `docs/evaluation/ACTUAL_CONTRACT_EVALUATION.md`; departures
are in `IMPLEMENTATION_DEVIATIONS.md`.
