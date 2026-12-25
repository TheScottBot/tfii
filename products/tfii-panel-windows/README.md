# tfii-panel-windows

The Windows search panel (specification section 13, WE12; WD17): C# and
WinUI 3, a pure consumer of the daemon's protocol. This folder holds so far
the part that needs no window (T12a): the generated protocol types, the
portable core, and the thin Win32 layer under it. The WinUI application, its
window, tray icon and Narrator checks follow in T12b.

## Layout

| Project | What it holds |
|---|---|
| `src/Tfii.Protocol` | `Generated.cs`, the strict C# types generated from `shared/protocol` by `shared/rust/tfii-csharp-codegen`, and the bounded line codec |
| `src/Tfii.PanelCore` | the view model; the summon triggers, the Right Shift double tap detector, the Windows clash table and hot key registration; the theme loader and contrast check over the shared theme files; the daemon client over the named pipe and lending before focus. No WinUI and no platform invoke |
| `src/Tfii.PanelWin32` | the thin implementations of the core's interfaces: the pipe at identification level and its server's user, the account's own user and session, `RegisterHotKey`, and the shared Rust rules through the C ABI |
| `tests/Tfii.PanelCore.Tests` | MSTest suites for the core, with doubles for every Win32 call; portable |
| `tests/Tfii.PanelWin32.Tests` | MSTest suites for the thin layer against Windows and the C ABI library; Windows only |

## Generated types

`src/Tfii.Protocol/Generated.cs` is written by

```sh
cargo run --quiet --package tfii-csharp-codegen > products/tfii-panel-windows/src/Tfii.Protocol/Generated.cs
```

and never edited by hand. The generator writes the finished layout itself,
with no formatter, so the repository check's generated drift rule
regenerates it and compares on any machine, macOS included, with no .NET SDK.
Objects are sealed records that refuse unknown and repeated keys; choices
are abstract records with one nested record per alternative; every bounded
string, integer and list checks its bound in its constructor, lengths in
Unicode scalars as JSON Schema counts them.

## What the panel speaks itself, and what it calls

The panel speaks the protocol itself, with the generated types (section 3,
WD17): the pipe, hello at protocol 0.3, and the consumer operations follow
`shared/protocol/TRANSPORT.md`, as the macOS panel does in Swift. The values
it shares with `tfii-client` (the busy pipe wait, the call, write and focus
timeouts, the pipe name) are a deliberate copy in `DaemonContract`, and
`DaemonContractTests` reads the Rust sources and fails when the two differ
(datum 0.7), as the macOS panel's `DaemonContractTests` does.

Two rules are not copied but called, through
`shared/rust/tfii-drawn-panel-ffi`'s C ABI (`include/tfii_panel_rules.h`),
the library both panels already link:

- lending the foreground before a focus (section 9, WD23): the decision is
  `shared/rust/tfii-foreground-lending`, and its `AllowSetForegroundWindow`
  call is the one a consumer makes. The panel lists the providers, passes the
  listing and the Thing's provider to `tfii_lend_foreground`, and sends
  `focus` whatever came of it;
- the displayable text rule for every provider text the panel shows
  (`shared/rust/tfii-displayable-text`, section 13), through
  `tfii_displayable_text`.

## Building

The SDK is pinned by `global.json` (.NET 11, SDK 11.0.101, latest patch)
and every package exactly by `Directory.Packages.props`. Every warning is an
error, nullable references are on, and no project allows unsafe code. On
Windows, from the repository root:

```sh
cargo build --locked -p tfii-drawn-panel-ffi
dotnet build products/tfii-panel-windows/Tfii.PanelWindows.slnx -p:TfiiPanelRulesLibraryDirectory="$PWD/target/debug"
dotnet test products/tfii-panel-windows/Tfii.PanelWindows.slnx --no-build
```

TESTING.md says what each suite covers; the `windows-panel` job of
`.github/workflows/ci.yml` builds and tests it.
