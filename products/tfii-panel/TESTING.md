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

The suites are in the order of the test pyramid ([TESTING.md](../../TESTING.md)
at the root, The test pyramid), which says what belongs in each layer, how
long each takes and which tests are slow because they are exhaustive. A
placement rule is tested in `TfiiPanelCoreTests`, where
`swift test --filter PanelGeometryTests` takes a fraction of a second, and only
AppKit's own answers in `TfiiPanelInterfaceTests`.

| Suite | What it covers |
|---|---|
| `TfiiProtocolTests` | the generated Swift types decode and re-encode every example message, and refuse what the schema forbids |
| `TfiiPanelCoreTests` | trigger parsing, the double tap detector, the theme format and contrast, the System theme's strengthening (DP3), and the native panel's geometry (`PanelGeometryTests`): the list ending where one of the table's rows does at 100%, 200% and 300% for every order of rows of two and three lines, one gap between any two rows, a row's lines and icon centred, the panel's parts filling it without overlap, for both built in themes and every token at the ends of its range |
| `TfiiPanelModelTests` | the daemon client over a real Unix socket and against doubles, the view model (a row's line as the daemon's context line, never with the kind and application put in front again, and its spoken label, which reads the neighbours' arrows as words, a tab's neighbours on a line of their own with the unseen mark before each arrow, and an arrow in a parent's title splitting nothing), the summon link, the tray menu, settings and the bundled resources |
| `TfiiPanelInterfaceTests` | accessibility of every element, the tray menu and icon against the Rust golden images, contrast at run time, focus decisions with a window double, the drawn panel's presenter, the native panel's real views standing where the geometry puts them at the heights the real table's rows have on each screen, rows as tall and as many in both panels, the selected row whole all the way down and back up, hit testing by each row's own height, the selection and the text ending before a scroll bar that is always shown, neighbours kept on their sides whichever way their titles run, and the information property list, with no window seen on the screen |

`sh products/tfii-panel/scripts/check-release-link.sh`, after both library
profiles are built, proves the release build links only the release library
(the checks stage `swift-release`). The checks stage `macos-release` builds
the release app with `packaging/macos/build-release.sh`, signed ad hoc, with
the resource bundle in `Contents/Resources`.

## Nothing on the screen

The interface tests never show a window anyone could see (T21); before,
every `swift test` left a block of search panels down the screen of whoever
ran it. `Tests/TfiiPanelInterfaceTests/UnseenWindows.swift` holds the one
way the tests show real windows:

- a real panel is given its real `PanelWindowSurface` only through
  `UnseenWindows.surface`, which first makes the panel fully transparent, so
  the window server composites nothing for it, and lets clicks through, so
  it can take no click meant for a window beneath it. The panel is otherwise
  shown for real: ordered in on the screen with the pointer, with its frame,
  scale and first responder, and visible to every assertion. A panel moved
  off every screen would also be unseen, but its scale would then come from
  no screen, which the drawn panel's tests compare with the pointer's
  screen, so transparency is used rather than placement. It is ordered in
  without being given the keyboard (T36): before, a panel no one could see
  could take the keys typed into another application while the tests ran;
- a status item is made through `UnseenWindows.statusItemController`, whose
  window in the menu bar is made fully transparent the same way;
- every interface test case derives from `UnseenWindowsTestCase`, whose
  tear down fails the test if any window of the test process is ordered
  in, not fully transparent and over a screen, and then orders out every
  panel left shown. `UnseenWindowsTests` shows that decision catching an
  opaque or faint window over either of two screens, and passing a
  transparent one, one not ordered in and one off every screen, on
  described windows, so that no window is ever shown to prove it.

Per file:

| File | What it shows, and how it stays unseen |
|---|---|
| `DrawnPanelTests.swift` | drawn and native panels shown for real, focus taken through `KeyedWindowSurface` or `LoggingSurface` over an unseen surface; the router tests use presenter doubles and show nothing |
| `PanelWindowTests.swift` | the native panel shown for real through `KeyedWindowSurface` over an unseen surface |
| `ThemeContrastAtRunTimeTests.swift` | builds the native panel over an unseen surface; it never summons it |
| `TrayMenuBuilderTests.swift`, `IndependentInterfaceTests.swift` | a real status item with a transparent window, removed at the end of each test; the menu bar still makes room for it while the test runs, the one trace left |
| `PanelFocusTests.swift`, `IndependentFocusProbeTests.swift` | the focus decision through `PanelSurfaceDouble`: the panel window is built but never shown |
| `TrayIconRendererTests.swift`, `InfoPropertyListTests.swift` | images and the property list only; no window |

No test needs a window that can be seen, and none is given the keyboard.
Whether the real panel becomes key is the deviation below.

## Testing deviations

A test never gives a panel the keyboard (T36), so whether the real panel
becomes key when summoned is tested as a decision on a window double, and
confirmed at the author's gate. A status item a test shows takes room in the menu bar for
the moment the test runs, though its window is transparent.

## Author gates

WE9: the tray icon judged beside Thyme's and Punchline's, its menu opened by
mouse and keyboard, a summon by double tap of Right Command and by a chord,
searching and focusing by keyboard alone, then with VoiceOver, the Thyme
theme judged against Thyme, and System and a user theme tried. WE14: the
drawn panel by keyboard, a dead key, CJK input and the VoiceOver script.
WE10: after a reboot, the double tap summons the installed panel without a
terminal.
