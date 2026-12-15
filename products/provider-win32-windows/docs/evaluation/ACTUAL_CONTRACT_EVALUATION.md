# Actual contract evaluation: provider-win32-windows

The Plan stage record for the Windows window provider. Shared facts are in
`shared/docs/evaluation/ACTUAL_CONTRACT_EVALUATION.md`.

## Items this product owns

| Item | Where read or run | State on 15 December 2026 |
|---|---|---|
| Enumeration, attributes and event hooks (WD16) | `windows-sys` 0.61.2 bindings, read 15 December 2026; the experiment kit's `WindowSurvey.cs` and `NativeMethods.cs` | Read; WD16 decided as proposed in revision 28: Win32 alone, no UI Automation |
| Publishing rule (experiment 9) | Section 9, revision 27 | Built to it; experiment 9's own results are held privately |
| Virtual desktops (experiment 10) | Section 9, revision 27; `IVirtualDesktopManager` in `shobjidl_core.h` | Built to it: a shell cloaked window on another desktop is published, and a failed query counts as not |
| Foreground restrictions and elevation (WF17, WF18, WF24) | Section 9, revision 27; the kit's `ForegroundProbe.cs` and `ProbeProgram.cs` | Built to it; whether a token of an elevated process can be read is the author gate's |
| The foreground lent by the consumer (WD23) | Section 9, revision 27 | Consumers' part, not this provider's: it is correct with or without the right lent |
| Resync interval and focus confirmation wait | Appendix A, revision 28 | 30 seconds (5 seconds once a provider can be told the panel is open) and 300 milliseconds, accepted by the author on 15 December 2026 |
| Windows transport (WD15) | Section 4 | Not built: the executable ends with `endpoint_unknown` |
| Minimum Windows version (WD11) | Experiments 9 to 14 | Not done |

## WE11: development (15 December 2026)

The provider is built and tested against an in memory double of the Win32
layer and the daemon double. The Win32 layer was compiled and linted for
`x86_64-pc-windows-msvc` but has not run: this development machine is a
Mac.

### Shape

- `src/window_system.rs`: the narrow trait the logic reaches Win32 through,
  in plain types. `src/win32/` is its one implementation, built on Windows
  alone, holding every `unsafe` block, each with a `SAFETY` comment. Its
  style constants are checked against `windows-sys` when it compiles.
- `src/publishing_rule.rs`: section 9's rule, one named predicate per
  exclusion, applied in a fixed order so a window is counted once under its
  first reason; then the application, named by `FileDescription`, falling
  back to the executable's file name. The last condition, not one of tfii's
  own windows, is a predicate over the executable's file name, checked when
  the process is described, once per process, after the reading's
  predicates. The file name is the bundle identifier the
  schema allows on Windows, and the icon reference.
- `src/window_tracker.rs`: local ids never reused within a session, a
  handle reused by another process treated as a new window, and per window
  coalescing: a change after a quiet interval is published at once, others
  wait for the interval to end, and a window withdrawn and restored within
  the interval costs nothing.
- `src/window_provider.rs`: reads after a short settle time following
  signals, a full read when signals are lost or past their bound, a resync
  every 30 seconds, degraded status for a missing event hook or virtual
  desktop manager, the elevated mark read for a process when its first
  window is published, and focus as steps the session drives: restore if
  minimised, `SetForegroundWindow`, then look every 25 ms for at most
  300 ms. Success only when `GetForegroundWindow` is the window or one it
  owns, through at most 16 owners, and the window is not minimised;
  otherwise `elevated_target` when the mark says elevated, else
  `foreground_refused`.
- `src/provider_session.rs`: one loop over the daemon's focus requests, the
  hook's signals and whatever falls due. Unlike the macOS provider there is
  no engine thread, since no Win32 call it makes waits on another
  application. The event hook has its own thread with a message loop, and
  hands handles over through a bounded channel. Work that falls due is
  done before signals, and at most a channel's worth of signals is taken
  in one turn. The hook's thread stops on an event it shares with its
  owner, never on its thread id, and a restart never blocks the loop.

### Questions for the author gate

- The provider declares no DPI awareness, so `GetWindowRect` gives bounds
  scaled for a process unaware of DPI on a scaled display.
- The token of an elevated process may refuse `TOKEN_QUERY` to a process
  without elevation; then the failure is `foreground_refused`, not
  `elevated_target`. The gate shows which.
- A provider ended by the WD19 mechanism without a signal it can catch says
  no goodbye; the daemon sees the connection end.

- A title still growing after three reads is withheld for that read,
  never published cut short; its next name change event reads it again.
- The Windows panel's executable name, `tfii-panel.exe` in
  `TFII_EXECUTABLES`, is the workspace's until WE12 and WE13 name it.

### Follow up

The coalescing rule, the observability lines and counts, and `SessionEnd`
are parallel by intent to the macOS provider's, and each says so where it
is written (T11's finding M3). Moving both into a shared crate under
`shared/rust` touches the macOS provider, so it is its own item. The
session loops differ and stay per product.
