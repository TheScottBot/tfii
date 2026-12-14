# tfii-provider-win32-windows

The Windows window provider (section 9's Windows counterpart, WD16, WE11).
Not built yet: the executable is empty until WE11, which waits on
experiments 9 and 10 on the Windows machine. It will run as its own
executable under the per user mechanism WD19 settles, as the macOS provider
runs under its LaunchAgent.

## Building

From inside this directory, `cargo build --locked`. Continuous integration
builds and lints it on Windows.

## Where it came from

A placeholder made at WE1 so the workspace holds every product from the
start.
