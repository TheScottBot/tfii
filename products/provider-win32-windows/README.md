# tfii-provider-win32-windows

The Windows window provider (section 9's Windows part, WD16, WE11): its own
executable, which lists the top level windows a user would switch to,
watches them through an out of context event hook with a periodic resync,
publishes each to the daemon, and brings a window to the foreground when
asked to focus it, counting a focus as taken when the window, or a window
it owns such as a dialog it shows, is then in front. It uses documented Win32 and COM calls only, needs no
special permission, and never asks for elevation.

It will run under the per user mechanism WD19 settles, as the macOS provider
runs under its LaunchAgent; the daemon never starts it. Started before the
daemon listens, it waits up to 30 seconds for it. Nothing tells a process
that a named pipe was created, so it tries again, after 50 milliseconds at
first and then at most once a second. Meeting the daemon late is a normal
start and writes nothing; giving up writes why it waited, the attempts and
the time. It writes one JSON object per line to
standard error, never a window's title or an executable's name.

Until the Windows transport of WD15 is built, `DaemonEndpoint::for_current_user`
has no endpoint on Windows, so the executable writes a `provider_start_failed`
line with `endpoint_unknown` and ends. Everything else is built and tested
against the daemon double.

## Building

From inside this directory, `cargo build --locked`. The Win32 layer
(`src/win32/`) is built on Windows alone; on any other platform the
executable says `not_windows` and ends, and the logic and its tests build
everywhere.

## What it publishes

A window is published when it is visible, top level, titled, sized, not a
tool window, not owned, not one that never activates (each of the last three
unless it has `WS_EX_APPWINDOW`), not cloaked, except by the shell for
being on another virtual desktop, and not one of tfii's own windows. Each exclusion is a named predicate in
`src/publishing_rule.rs`. Its application is named by the executable's
`FileDescription`, falling back to the executable's file name, which is
also its identifier; a Store application's frame is credited to the
application it hosts.

## Where it came from

Written for WE11, from section 9 and Appendix A of specification revision
27, and the experiment kit's probe. The Plan stage record and WE11's
development notes are `docs/evaluation/ACTUAL_CONTRACT_EVALUATION.md`.
