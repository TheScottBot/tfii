# Testing: tfii-panel-windows

The tests use MSTest, the framework WinUI 3's unit test applications use,
so the window tests that follow in T12b, which need `[UITestMethod]` on the
UI thread, run in the same framework as these.

On Windows, from the repository root, after building the C ABI library:

```sh
cargo build --locked -p tfii-drawn-panel-ffi
dotnet build products/tfii-panel-windows/Tfii.PanelWindows.slnx -p:TfiiPanelRulesLibraryDirectory="$PWD/target/debug"
dotnet test products/tfii-panel-windows/tests/Tfii.PanelCore.Tests --no-build
dotnet test products/tfii-panel-windows/tests/Tfii.PanelWin32.Tests --no-build
```

| Suite | What it covers |
|---|---|
| `DoubleTapDetectorTests` | two taps of Right Shift within the interval summon on the second release; only Right Shift counts; the Left Control Windows sends with AltGr (injected, or scan code 0x21D) never resets the detector, and a Left Control the user presses does; any other key between or held through the taps stops them; the interval bounds the second press and each hold, the second hold included; a repeated press is one press; the interval is refused outside 100 to 1000 milliseconds, never clamped |
| `SummonTriggerTests` | the default is `control+alt+space`; configuration text is read case folded and written in one form; Right Shift is the only double tap offered; every malformed trigger is refused with its category; a refusal repeats only printable ASCII |
| `TriggerClashTableTests` | the default warns that AltGr and Space also summons; Alt+Space, Ctrl+Space, Ctrl+Shift+Space and double Right Shift are warned and accepted; a warning is shown once per trigger |
| `HotKeyRegistrationTests` | the chord registers with its modifier flags and `MOD_NOREPEAT`; a chord refused with 1409 is reported naming the chord, and no other chord is registered |
| `ThemeLoaderTests` | the built in themes read by the format alone; every token of the schema has its rule; the visible text sets are the schema's pattern; each file rule refuses in the README's order, naming the field; a user theme cannot take a built in name in any spelling the skeleton catches |
| `ThemeContrastTests` | WCAG ratios; Thyme meets every pair and System is skipped until resolved; a shortfall names both tokens and the ratio cut to two places; the large text rule; the pairs are the README's table, read from the README |
| `ProtocolLineTests` | a request is one line; a response reads into the generated types; a line too long or not UTF-8 is refused before parsing; an unknown field or repeated name is refused |
| `GeneratedReaderTests` | an escaped lone surrogate in a method, a member name, a discriminator or a constant is a refusal, never a System.Text.Json exception; a string over its length, an integer out of range, a fraction, an exponent or -0, null for an optional field and an unknown discriminator value are refused; a list over its count is refused before any element is read |
| `DaemonConnectorTests` | hello as a consumer at protocol 0.3 on the pipe named for the user and session; a pipe held by another user, or one whose user cannot be read, is closed before anything is written and not retried; a busy pipe is waited out with doubling pauses for at most 500 milliseconds; a missing daemon is not waited for; a provider grant is refused |
| `DaemonSessionTests` | a change event is set aside while a call reads its own answer; request ids count from 1; a refusal carries its reason; a call with no answer, or whose request the daemon never reads, ends the session at its timeout and not a moment before, on a clock moved by hand; the daemon closing ends it |
| `LendingBeforeFocusTests` | the providers are listed and lent to before `focus` is written, for the Thing's own provider; `focus` is sent whatever lending came to, and when the providers cannot be listed |
| `DaemonContractTests` | the busy pipe wait, the timeouts and the pipe name equal `tfii-client`'s, read from its Rust sources; the search limit equals the macOS panel's |
| `CopiedValueTests` | the double tap interval and its range and the client name equal the macOS panel's Swift; the contrast thresholds, the large text size and the pairs equal `shared/theme/README.md` |
| `PanelViewModelTests` | summoning, every provider text through the shared rule, a row's line as the daemon's context line without the kind and application put in front again and its spoken label, which reads the neighbours' arrows as words, a tab's neighbours on a line of their own with the unseen mark before each arrow, an arrow in a parent's title splitting nothing, an empty context line still naming the application and kind, selection kept across searches, focus through the Thing's provider, failure notices, the query bound, the trigger dismissing, focus in flight, and the not focused notice above others |
| `PanelWin32Tests` (Windows only) | lending and displayable text through the C ABI library; the account's user and session; a missing pipe reported as missing; the server user read from a real pipe this process serves, equal to its own SID, with bytes carried through it; a pipe whose every instance is connected reported busy; a chord registered once and refused with 1409 the second time |
| `PanelRulesHeaderTests` (Windows only) | every status number and define of `include/tfii_panel_rules.h` has its C# copy with the same value; each declaration is called as Cdecl with the header's parameters, in order, by name, type and direction |

The C ABI itself is tested in Rust, on every platform, by
`shared/rust/tfii-drawn-panel-ffi/tests/panel_rules_abi.rs`, including its
header against the library.

It ran on Windows CI in check runs 49777461564 and 49782014463, the second
with fifteen planted faults each caught by the test meant for it, and runs
in the `windows-panel` job of `.github/workflows/ci.yml`: restore, build,
and both test projects. The restore is in locked mode against the committed
`packages.lock.json` files.

## On a Mac

Only what calls Windows needs Windows. With the .NET SDK `global.json` names,
the checks stage `csharp-tests`, part of every push where `dotnet` is
installed, compiles every project here with warnings as errors, the
`(Windows only)` suites included, and runs `Tfii.PanelCore.Tests`:

```sh
sh .githooks/checks.sh csharp-tests
```

The tests take about a tenth of a second, and the stage a few seconds once
the packages have been fetched. The `(Windows only)` suites run in the
`windows-panel` job.
