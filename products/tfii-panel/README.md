# tfii-panel

The macOS search panel (specification section 13, WE9): a Swift AppKit app
that is a pure consumer of the daemon's protocol. It is summoned by a double
tap of Right Command (or the configured trigger), by the link
`tfii://summon`, or from its tray icon's menu.

## Building

The tray icon is drawn by the Rust crate `shared/rust/tfii-tray-icon`
through the C ABI of `shared/rust/tfii-drawn-panel-ffi`, linked as a static
library. SwiftPM cannot run cargo, so the library is built first, by a script,
before any `swift build` or `swift test`:

```sh
sh products/tfii-panel/scripts/build-rust-library.sh
cd products/tfii-panel
swift build -Xswiftc -warnings-as-errors
swift test
```

The script builds with `cargo build --locked` and copies only the static
library into `.build/tfii-drawn-panel-ffi/` here, named for its profile:
`libtfii_drawn_panel_ffi_debug.a` by default, and
`libtfii_drawn_panel_ffi_release.a` when given `release`, for the app bundle.
`Package.swift` searches that one folder. SwiftPM's default build system
ignores a configuration condition on linker settings (both search paths and
linked libraries reach every link), so the profile is chosen by import:
`TrayIconRenderer.swift` imports `CTfiiDrawnPanelFFIDebugLink` in a debug
build and `CTfiiDrawnPanelFFIReleaseLink` otherwise, and each of those module
maps links only its own library.

For T10, and any release build: build both libraries, then run

```sh
sh products/tfii-panel/scripts/check-release-link.sh
```

which links the release build with the debug library hidden (it must link)
and with the release library hidden (it must not), so a release app that
would carry the debug library fails the check.

The C header is read in place from `shared/rust/tfii-drawn-panel-ffi/include`
through the module map in `Sources/CTfiiDrawnPanelFFI`, so there is no second
copy of it.

`swift run TfiiPanel` starts the panel without a bundle, which is enough to
see it work, but macOS grants Accessibility only to an app in an Applications
folder (WF15), and the summon link and Start at login need the installed
`.app`. WE10 builds that bundle from `AppBundle/Info.plist`, which declares
the `tfii` scheme, the identifier `io.github.thescottbot.tfii-panel` (WD12)
and `LSUIElement`, and copies in the resource bundle
`TfiiPanel_TfiiPanelModel.bundle` that SwiftPM builds beside the executable.

For T10: the themes and the font are found through `Bundle.module`, which in
an app looks for `TfiiPanel_TfiiPanelModel.bundle` in the app's
`Contents/Resources`. The bundle must be copied there, whole; without it the
panel cannot load its built in themes or JetBrains Mono.

## Layout

- `Sources/TfiiProtocol`: the protocol's types, generated from
  `shared/protocol`.
- `Sources/TfiiPanelCore`: the trigger parser, the double tap detector and the
  theme format, with no AppKit.
- `Sources/TfiiPanelModel`: everything the panel decides, with no AppKit: the
  daemon client over the Unix socket (Network.framework, no Rust), the view
  model, the summon link, the tray menu as data, the settings and the bundled
  resources (`Themes` and `Fonts` are links to `shared/theme` and
  `third_party/jetbrainsmono`, IMPLEMENTATION_DEVIATIONS.md DP1).
- `Sources/TfiiPanelInterface`: AppKit only: the panel window, the tray icon,
  the trigger monitors, Start at login and the application delegate.
- `Sources/CTfiiDrawnPanelFFI`: the module map declaring the Rust library's C
  ABI; `Sources/CTfiiDrawnPanelFFIDebugLink` and
  `Sources/CTfiiDrawnPanelFFIReleaseLink` each link one profile's library.
- `AppBundle/Info.plist`: the app's information property list for WE10.

## The daemon

The panel connects to `~/Library/Application Support/tfii/socket/tfiid.sock`,
says hello as a consumer, and keeps one session: searches and focuses are
made one at a time with a 6 second deadline (a focus has 2 seconds in the
daemon), the change feed is followed to refresh results, and providers are
listed every 30 seconds for the tray's status line. When the daemon cannot be
reached it retries after 1, 2, 4, 8, 16 and then every 30 seconds, saying
each retry once on standard error, and the panel and the tray say that it is
unreachable and why. A daemon that accepts and then drops connections is
retried on the same growing schedule: it starts again from 1 second only
after a connection has lasted 10 seconds (`lastingConnection`, an Appendix A
value to confirm at the WE9 author gate). After a reconnection, and after the
change feed lagged and was subscribed again, the panel searches again, since
changes may have been missed. A line the daemon sends that the panel cannot
use is logged by category (undecodable, oversized, unexpected response or
message) with its size, never its text; an oversized one ends the connection,
and the panel says so. A socket path too long for a Unix socket is refused
before connecting and logged as `socket_path_refused`, apart from a daemon
that is not running.

## Settings

Settings are kept in the app's user defaults (domain
`io.github.thescottbot.tfii-panel` once bundled) until the configuration
file's format is settled (IMPLEMENTATION_DEVIATIONS.md DP2): `summon_trigger`
(such as `double right-command` or `option+space`),
`double_tap_interval_milliseconds` (100 to 1000), `theme`, `panel_style`
(`native` or `drawn`), `show_in_tray` and `last_warned_trigger`. User themes
are read from `~/Library/Application Support/tfii/themes/*.json`, at most 64.

## Known limitations

- Secure Keyboard Entry does not stop the summon, because modifier changes
  still reach the monitor, but it appears to withhold other key presses, so
  while it is on the detector cannot see a letter typed between the two taps
  (WF6, WF16).
- The double tap needs the Accessibility permission. Without it the monitor
  installs but sees almost nothing (experiment 7); the panel says so, and the
  tray menu and the link still work. A chord needs no permission.
- A chord another application also binds is delivered to both; this cannot be
  detected at registration (experiment 8), so the clash table warns instead.
- The drawn panel style is WE14's. Until then choosing it shows the native
  panel with a notice saying so.
- The System theme follows the platform's colours, light and dark, Increase
  Contrast and the accent, but strengthens each one that falls short of AA
  by the least change that meets it, so it can look a little stronger than
  other applications: in light the secondary and dim text are the same grey,
  and the outline and divider are a mid grey (IMPLEMENTATION_DEVIATIONS.md
  DP3, resolved 13 December 2026).
- Whether the window becomes key when summoned is checked on the window
  itself, and a summon of a panel already shown but without focus asks for
  focus again. Tests cover that decision with a window double, since a test
  runner has no active app; that the real panel takes typing after a summon
  by the link or the trigger, while already shown behind another window, is
  confirmed on the Mac at the author gate. If it does not, the panel says
  so and logs `panel_focus_not_taken`.

## Tests

`swift test` runs every suite. `TfiiPanelModelTests` drives the client, the
view model, the link, the tray menu, the settings and the resources against
doubles and a real Unix socket. `TfiiPanelInterfaceTests` checks the panel's
accessibility (every element has a role and a label, rows read their whole
content, the result count is announced, notices carry a symbol and text),
the tray menu and status item, the tray icon's pixels against the Rust
crate's golden images through the C ABI, contrast at run time in light and
dark, and the information property list.
