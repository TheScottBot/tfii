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
| `TfiiPanelModelTests` | the daemon client over a real Unix socket and against doubles, its wait for the daemon (`DaemonWaitTests` with time moved by hand, `DirectoryWatchTests` with real sockets in a scratch folder), the double tap told from modifier changes and the count of keys pressed (`DoubleTapWatchTests`, with both made in the test and never the keyboard's), when the Accessibility permission is read again (`AccessibilityTrustWatchTests`, with a notification name of its own and never the system's), the view model (a row's line as the daemon's context line, never with the kind and application put in front again, and its spoken label, which reads the neighbours' arrows as words, a tab's neighbours on a line of their own with the unseen mark before each arrow, and an arrow in a parent's title splitting nothing), the summon link, the tray menu, when the permission window opens and closes, what it says for each version of macOS and the one address it opens (`PermissionExplanationTests`, with the status, the settings, the version and what opens the address given by the test), settings and the bundled resources |
| `TfiiPanelInterfaceTests` | accessibility of every element, that the monitors ask for modifier changes and never key presses and that the permission is watched before macOS 27.3 and never from it (`DoubleTapMonitorTests`, which starts no real monitor, reads no real permission and gives the version itself), the permission window's buttons, keys, labels and text fitting at up to twice its size (`PermissionWindowTests`), the tray menu and icon against the Rust golden images, contrast at run time, focus decisions with a window double, the drawn panel's presenter, the native panel's real views standing where the geometry puts them at the heights the real table's rows have on each screen, rows as tall and as many in both panels, the selected row whole all the way down and back up, hit testing by each row's own height, the selection and the text ending before a scroll bar that is always shown, neighbours kept on their sides whichever way their titles run, the information property list, and what each action costs the processor (Processor budgets, below), with no window seen on the screen |

`DemoRecording` is no test of the panel and is always skipped here:
`sh products/tfii-panel/scripts/record-demo.sh`, or `mise run demo`, runs it to
make `docs/images/tfii-demo.gif` again, after a change to how the panel looks.
It shows nothing on the screen and reads nothing from it.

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
- the question about Start at login and the permission window are made through
  `UnseenWindows.loginQuestion` and `UnseenWindows.permission`, transparent in the
  same way and shown without activating the test runner;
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
| `PanelCostTests.swift` | the native panel shown for real the same way, always on the sharpest screen, so that its cost does not depend on where the pointer is |
| `ThemeContrastAtRunTimeTests.swift` | builds the native panel over an unseen surface; it never summons it |
| `TrayMenuBuilderTests.swift`, `IndependentInterfaceTests.swift` | a real status item with a transparent window, removed at the end of each test; the menu bar still makes room for it while the test runs, the one trace left |
| `PanelFocusTests.swift`, `IndependentFocusProbeTests.swift` | the focus decision through `PanelSurfaceDouble`: the panel window is built but never shown |
| `TrayIconRendererTests.swift`, `InfoPropertyListTests.swift` | images and the property list only; no window |

No test needs a window that can be seen, and none is given the keyboard.
Whether the real panel becomes key is the deviation below.

## Processor budgets

The native panel may use at most 3% of one core at full clock while an arrow
key is held (30 a second), while typing (10 a second) and while Things change
(10 a second), in a release build (specification revision 34). `PanelCostTests`
holds each action to a number of instructions, since time varies with the
clock and with what else runs, and instructions hardly do: ten runs, five of
them with ten busy processes beside them, differed by less than 5% for every
action above 2 million.

50 results of three lines, Thyme, on a screen at 200%, in millions of
instructions, measured on 26 December 2026 on an Apple M6:

| Action | Release | Release budget | Debug | Debug budget |
|---|---|---|---|---|
| An arrow key between two rows in view | 2.4 | 3.9 | 2.9 | 4.2 |
| An arrow key that scrolls the list | 3.3 | 5.3 | 3.9 | 5.8 |
| Typing that finds the same results | 4.3 | 6.4 | 4.6 | 6.5 |
| Typing that finds other results | 12.5 | 19 | 33.7 | 50 |
| Decoding the daemon's answer, once for each key typed | 15.4 | 20 | 42.9 | 50 |
| Closing and opening | 35.5 | 54 | 56.3 | 85 |
| A render with nothing changed | 0.5 | 1 | 0.8 | 1.3 |
| Things changed, same results | 0.7 | 1.5 | 1.0 | 1.5 |
| 20 ms of an open panel left alone | 0.2 | 1.5 | 0.2 | 1.5 |
| Things changed while hidden | 0.3 | 1.5 | 0.3 | 1.5 |

The checks run the debug build. For the release build:

```sh
swift test -c release -Xswiftc -enable-testing --filter PanelCostTests
```

How the percentage becomes a number of instructions:

- 3% of one core is 30 ms of processor time in a second: 1 ms for each of 30
  arrow keys, 3 ms for each of 10 keys typed.
- 7 million instructions to the millisecond is taken as the rate, which makes
  the ceiling 7 million for an arrow key and 21 million for a key typed. It is
  a cautious rate: at full clock this Mac retired 15 to 24 million.
- A budget is about one and a half times what was measured, and never above
  the ceiling. The last three rows are so small that they share one budget.
- Each action ends when what it changed has been drawn, which a view of one
  point says, drawn after the panel's others. What that view costs is taken
  off. Only the panel left alone is given a time, 20 ms, as nothing happening
  is what it measures. Its cheapest series counts, since AppKit still tidies
  up after the panel's start in the first ones, so it shows only work that
  falls in every series (T51).
- What a panel draws by itself, later or less often, is counted instead: after
  opening, a render, an arrow key, typing, a change of the Things and hiding,
  `PanelWorkCountTests` leaves the panel alone for 400 ms, in which no row may
  be drawn and no frame given. That is long enough for a timer of 300 ms. The
  panel ships no timer that draws, so nothing is excepted.
- A key typed costs its decoding as well: 20.0 million when the results stay
  the same, and 28.3 when every key finds other results. The second is over 21
  million, and was 1.1 ms of the 3 ms allowed when measured at full clock.

**Activity Monitor reads higher.** For light work macOS uses an efficiency core
at a low clock, where the same instructions take several times as long. Measured
with an arrow key at 30 a second:

| | Instructions for a key | Time for a key | Of one core |
|---|---|---|---|
| At full clock, one key straight after another | 2.5 million | 0.16 ms | 0.5% if 30 a second cost the same |
| At 30 a second, as macOS schedules it, about 1.3 GHz | 2.7 to 3.5 million | 2.5 to 2.9 ms | 7.6 to 8.5% |

Keys a thirtieth of a second apart find colder caches than keys straight after
one another: each took about 3.5 million cycles, which at full clock would be 2
to 3% of a core, under the ceiling but by less than the first row suggests.

So a percentage read while a key is held says as much about the clock as about
the panel. Compare instructions.

A budget that fails means that something is done again for nothing; look for it
before raising the budget. `PanelWorkCountTests`, in the same file, usually
says what: it counts the rows drawn and the frames given to the window for each
action, and holds on any machine. Where instructions are not counted, as on
most virtual machines, the budgets are skipped with that reason and the counts
still run.

Not budgeted: the first summon after the start, about 690 million instructions
and 50 ms, and making the panel, about 240 million. Nearly all of both is AppKit loading
what it needs once.

## Testing deviations

A test never gives a panel the keyboard (T36), so whether the real panel
becomes key when summoned is tested as a decision on a window double, and
confirmed at the author's gate. A status item a test shows takes room in the menu bar for
the moment the test runs, though its window is transparent.

No test starts the real monitors or reads the real count of keys, since both
depend on what the person at the Mac is doing. That macOS gives the installed
panel its modifier changes with nothing allowed, and shows no prompt when the
monitors start, is confirmed at the author's gate.

No test opens System Settings. That the address opens the page with the
permission, and that the real app hands it on, is confirmed at the author's gate.

## Author gates

T84, the permission window, on macOS 27.3 or later with the window provider
allowed nothing and `permission_explained` not yet set: the window opens once,
after the question about Start at login is answered, and not over it; its text
matches what System Settings then shows; Open System Settings opens the page with
the permission, with the window still open beside it; it can be used by keyboard
alone and read with VoiceOver; it closes by itself within about a minute of
allowing every app, and "Choose what tfii can see…" goes from the menu. With Choose
Apps, the menu entry stays and opens the window. After quitting and opening the
panel, the window does not open by itself.

T84, on macOS 27.3 or later, with the panel's entry removed from Accessibility:
starting the panel brings no prompt; the double tap summons over other
applications and dismisses the open panel, also straight after typing; and
Option with a letter, twice, does not summon when the trigger is a double tap of
that Option. Before macOS 27.3, on a Mac that has it: the panel says that
Accessibility is not granted until it is; then the double tap summons, and
Option with a letter, twice, does not.

WE9: the tray icon judged beside Thyme's and Punchline's, its menu opened by
mouse and keyboard, a summon by double tap of Right Command and by a chord,
searching and focusing by keyboard alone, then with VoiceOver, the Thyme
theme judged against Thyme, and System and a user theme tried. WE14: the
drawn panel by keyboard, a dead key, CJK input and the VoiceOver script.
WE10: after a reboot, the double tap summons the installed panel without a
terminal.
