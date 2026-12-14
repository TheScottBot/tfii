# Testing: tfii-panel

The panel links the drawn panel's Rust library, which SwiftPM cannot build,
so the library is built first. From the repository root:

```sh
sh products/tfii-panel/scripts/build-rust-library.sh
cd products/tfii-panel
swift format lint --strict --recursive Package.swift Sources
swift build -Xswiftc -warnings-as-errors
swift test
```

| Suite | What it covers |
|---|---|
| `TfiiProtocolTests` | the generated Swift types decode and re-encode every example message, and refuse what the schema forbids |
| `TfiiPanelCoreTests` | trigger parsing, the double tap detector, the theme format and contrast, and the System theme's strengthening (DP3) |
| `TfiiPanelModelTests` | the daemon client over a real Unix socket and against doubles, the view model, the summon link, the tray menu, settings and the bundled resources |
| `TfiiPanelInterfaceTests` | accessibility of every element, the tray menu and icon against the Rust golden images, contrast at run time, focus decisions with a window double, the drawn panel's presenter, and the information property list |

`sh products/tfii-panel/scripts/check-release-link.sh`, after both library
profiles are built, proves the release build links only the release library
(the checks stage `swift-release`). The checks stage `macos-release` builds
the release app with `packaging/macos/build-release.sh`, signed ad hoc, with
the resource bundle in `Contents/Resources`.

## Testing deviations

A test runner has no active app, so whether the real panel becomes key when
summoned is tested as a decision on a window double, and confirmed at the
author's gate.

## Author gates

WE9: the tray icon judged beside Thyme's and Punchline's, its menu opened by
mouse and keyboard, a summon by double tap of Right Command and by a chord,
searching and focusing by keyboard alone, then with VoiceOver, the Thyme
theme judged against Thyme, and System and a user theme tried. WE14: the
drawn panel by keyboard, a dead key, CJK input and the VoiceOver script.
WE10: after a reboot, the double tap summons the installed panel without a
terminal.
