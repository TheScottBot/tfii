# Actual contract evaluation: provider-macos-windows

The Plan stage record for the macOS window provider. Shared facts are in
`shared/docs/evaluation/ACTUAL_CONTRACT_EVALUATION.md`.

## Items this product owns

| Item | Where read or run | State on 10 December 2026 |
|---|---|---|
| Accessibility enumeration, attributes and observers (section 9) | Shared record, section 5; `shared/docs/evaluation/reading/apple.md` sections 1 to 3 | Read. Behaviour of `kAXRaiseAction` and notification delivery are undocumented |
| Window titles without Screen Recording (WF1) | Shared record, section 5 | Read: titles from `kAXTitleAttribute` |
| Platform window number as an anchor (section 4) | Shared record, section 5 | Read: no public mapping from an accessibility element to a window number exists, so this provider cannot supply one through public API |
| Degraded status without the grant (section 9) | Shared record, experiment probe | Run: untrusted, every application answers `apiDisabled`, and nothing prompts |
| Activation from a background process (sections 8 and 9) | Shared record, finding WF8 | Read: not guaranteed since macOS 14; experiment 2 decides |
| Bridging crate and unsafe wrapper (section 3) | Shared record, section 7 | Read and probed: `objc2-application-services` 0.3.2; all functions `unsafe fn`, so a thin safe wrapper lives here |
| Experiments 1, 2, 3 and 4 | Shared record, section 8 | Not done: need the author to grant Accessibility to a signed probe |
| Minimum macOS version (WD11) | Experiments 1 and 2 | Not done |

## WE7: development (12 December 2026)

The provider is built and tested against an in memory double of the window
system. It has not yet run against the real Accessibility API: this
development process is not trusted (`AXIsProcessTrusted` answered false on
12 December 2026), so no manual run was made, and none may be until the
author's gate.

### Shape

- `src/window_system.rs`: the narrow trait the logic reaches the platform
  through. `src/accessibility.rs` is its one implementation, built on macOS
  alone, and holds every `unsafe` block of the product, each with a `SAFETY`
  comment. Every call into it runs inside an autorelease pool, since the main
  thread drains none of its own: without them, listing applications grew
  about 550 bytes a call. An observer's reference constant is made with
  `Box::into_raw` and freed with `Box::from_raw` once its source has left the
  run loop. Geometry is read through a trait that ties each type to its value
  kind. A read asks between one window's messages and the next whether a
  focus waits, and gives up, keeping nothing of it, when one does. An
  application's launch identity is its process's start time from the kernel
  (`proc_pidinfo`), which every process has: the workspace's launch date is
  absent for an application Launch Services did not start, as for two of
  fourteen regular applications on the development machine.
- `src/publishing_rule.rs`: section 9's rule. A window is published when its
  title shows something and either its subrole is `AXStandardWindow` or it
  reports itself minimised (`AXMinimized` true), whatever its subrole then
  (T7a, the author's decision of 13 December 2026): a title is untitled
  when nothing but white space and letters that draw nothing (the Egyptian
  hieroglyph blanks, the Khitan filler, the musical null notehead) is left
  after the shared rule for provider
  text in `shared/rust/tfii-displayable-text` (F1), the one the command line
  and the panels show titles by: control characters, the disguising
  characters (zero width spaces, direction marks and isolates, separators,
  the byte order mark, the soft hyphen, the Hangul fillers, tag characters
  and the other invisible format characters it lists), and joiners or
  variation selectors with no character they apply to. Its application
  needs a bundle identifier and a name within the schema's bounds. Frames are
  rounded to whole points and dropped when outside the schema's bounds.
- `src/window_tracker.rs`: matches each read to the windows already known by
  element equality, gives new windows local ids that are never reused within
  a session, and counts each window held back, once per reason. It tells a
  window that closed from one that stopped being publishable while open.
- The change coalescer, shared with the Windows provider since T22
  (`shared/rust/tfii-provider-support/src/change_coalescer.rs`): a window's first change after a quiet interval
  is published at once; later ones within the interval are held, and only the
  latest is published when it ends. A window that opens is added at once and
  one that closes is removed at once, dropping anything held. A window that
  goes untitled while open has its removal held for the interval, so a title
  flickering between blank and set publishes nothing.
- `src/window_provider.rs`: the logic over time, given the time by its
  caller. Signals are read after a settle time, so a burst becomes one read;
  a resync checks the permission, retries observers that could not be
  created, and makes every application due to be read again. Reads go one
  application at a time and stop whenever a focus waits, between
  applications and within one application's read; a read given up publishes
  nothing, goes behind every application already waiting, and is read whole
  later. After two give ups in a row an application's next read runs to its
  end, so a stream of focuses can neither starve the applications after a
  slow one nor the slow one itself; a focus waiting behind that read is still
  answered by its deadline, by the session. An application is known by its
  process id, launch identity and bundle identifier together, so a process id
  reused by another launch is forgotten with its windows and observer and
  observed afresh. One whose identity could not be read is observed afresh at
  every change of the list and read again, its windows kept for that read to
  confirm or remove, so a relaunch under its process id is never missed. A
  focus unminimises, then raises, which also proves the window is still
  there, and only then activates the application: a window gone is not
  found, and nothing else is brought forward. Each focus has 1.8 seconds from
  receipt; one that cannot start with time for its three messages before
  activation (1.2 seconds) is answered `timed_out`, counted, and never
  performed, and the wait for activation never runs past the deadline. A
  permission loss a focus finds is reported as degraded at once.
- `src/provider_session.rs`: the hello, the session and the driver. The main
  thread runs the logic and the run loop; the session runs on a second thread
  with its own runtime. Two bounded queues join them, and the session wakes
  the run loop whenever it hands over a focus request. Focus requests are
  answered in their own step, ahead of reads. The logic claims a request
  when it starts the focus; one still unclaimed at its deadline, as behind a
  single message stuck in a slow application, the session claims and answers
  `timed_out` itself, and the logic, finding it claimed, counts and logs it
  and never performs it. A rise in the client's dropped focus requests
  (`ConnectionCounters::dropped_requests`) is counted and logged at once as
  `focus_requests_dropped`. A full focus queue is answered
  at once as `provider_unavailable`, never dropped, and counted and logged as
  `focus_queue_full`. The logic never waits on the outgoing queue: when it is
  full the daemon has stopped reading, so the logic stops, counted and logged
  as `outgoing_queue_full`, and the session ends with it, even mid write.
- `src/main.rs`: the executable. When the session ends the process ends, and
  `launchd` starts it again (WD2). On `SIGTERM` the session says goodbye and
  the process exits cleanly. At its start the session waits for a daemon
  that is not yet listening, as `launchd` starts both `LaunchAgent`s together
  at login (T10a): after a missing socket or a refused connect it is woken by
  the daemon's socket taking its name, through `tfii_client::daemon_wait`
  (T41). A wait that ends connected, or is ended by `SIGTERM` or the logic
  stopping, writes nothing. One that ends with no daemon writes a
  `provider_waiting_for_daemon` line with the reason and the bound, and a
  `provider_daemon_wait_ended` line with the outcome (`gave_up` or `failed`),
  the attempts and the time waited. A refused hello is never
  tried again. Still not listening at the bound, the session ends
  `daemon_unreachable` as before.

### Values for the author (Appendix A)

| Value | Proposed | Why |
|---|---|---|
| Coalescing interval | 1 second | At most one update per window per second from a page that retitles constantly (experiment 1 saw dozens a minute) |
| Resync interval | 15 seconds | Catches a closure no notification reported, within the time a person looks for a window |
| Settle time after a signal | 100 milliseconds | One read for a burst of notifications |
| Messaging timeout | 0.4 seconds | One hung application cannot hold up the rest; three steps and the activation wait fit inside the daemon's 2 second focus timeout |
| Activation wait | 0.5 seconds | Not measured: experiment 2 recorded that activation works, not how fast. Open until the gate times it |
| Applications watched | 256 | Past it, applications are left unwatched and counted |
| Windows read per application | 256 | Past it, the rest are left and counted |
| Windows published | 2,000 | Below the daemon's 5,000 Things a session; past it, windows wait and are counted |
| Focus answer budget | 1.8 seconds from receipt | The daemon's 2 second focus timeout less a margin for the answer to travel |
| Least time to start a focus | 1.2 seconds | Its three messages before activation (unminimise, the raise action, making the window main), each up to the messaging timeout; counted from the number of messages, so the two cannot drift |
| Focus queue | 16 | Past it, a request is answered as busy and counted |
| Reads given up before one runs to its end | 2 in a row | A slow application still makes progress under a stream of focuses; the session's deadline answers any focus behind it |
| Outgoing queue | 64 | Past it, the daemon has stopped reading: the session ends and `launchd` starts the provider afresh |
| Safety check while waiting for the daemon | 5 seconds | The daemon's socket wakes the wait; this look is only for a change that was never told, or a daemon whose listen queue was full (T41) |
| Wait for the daemon at start | 30 seconds | More than two of `launchd`'s ten second restart throttles, so a daemon restarted with the provider is met within one wait; past it the session ends `daemon_unreachable` (T10a) |

### Findings

- Experiment 16 found a minimised Firefox window reporting subrole
  `AXDialog`. Under the standard subrole alone it dropped out of search when
  minimised, and the window experiment 2 restores could not be found. The
  author decided on 13 December 2026 to list it (T7a): a titled window that
  reports itself minimised is published whatever its subrole. Untitled
  windows are still never published, and a window of another subrole that is
  not minimised is still withheld and counted as `not_a_standard_window`.
  The window keeps its local id while minimised; minimising and restoring
  each publish one change of its `minimised` value, never a removal and an
  addition. Experiment 16 did not record the subrole after a restore; the
  provider assumes `AXStandardWindow` again. A read during a restore that
  finds the window no longer minimised but still `AXDialog` holds its removal
  for the coalescing interval, so a subrole that settles within a second
  publishes nothing extra, and one that stays `AXDialog` is withdrawn after
  the interval, as any dialog is. A real dialog, sheet or panel that reports
  itself minimised, which is rare, is published while it is minimised and
  focused by the same steps as any window: unminimise, raise, activate.
  Experiment 16 did not check whether Firefox keeps the same accessibility
  element across a minimise; if it replaced it, the window would be removed
  and added afresh under a new local id, with or without this change.
- No public mapping from an accessibility element to a window number exists,
  so the `window_number` anchor is never sent. Anchors carry the frame, the
  process identifier and the title.
- Experiment 1 saw no window created or destroyed notifications. A closed
  window is noticed by the focus change that usually follows it, and
  otherwise by the resync.
- The messaging timeout is set on the system wide element once the process
  is trusted, and tried again at each resync until it holds; each failure is
  counted and logged as `messaging_timeout_unset`.
- Focus now raises before it activates, where experiment 2 activated first.
  The gate confirms the raised window is the one in front.

### Dependency records (datum 0.13)

All six are macOS only, behind `cfg(target_os = "macos")`, and pinned
exactly. They were shortlisted in the shared record, section 7. `libc`, the
seventh, has its own record below.

| Field | `objc2` 0.6.5, `block2` 0.6.2, `objc2-foundation`, `objc2-app-kit`, `objc2-core-foundation`, `objc2-application-services` 0.3.2 |
|---|---|
| Behaviour | Bindings to the Objective C runtime, blocks, Foundation (notification centre, operation queue), AppKit (`NSWorkspace`, `NSRunningApplication`), Core Foundation (run loop, strings, arrays, booleans, geometry) and HIServices (Accessibility elements, values and observers) |
| Why not the standard library or the platform alone | Rust's standard library has no Objective C or Core Foundation bindings; writing them by hand means hand checked declarations for every function, class and constant, which is what these crates generate from Apple's headers |
| Maintenance | Active; one dominant maintainer, with the generated crates refreshed from each SDK. `cocoa` and `core-foundation` are deprecated in favour of these by their own maintainers |
| Licence | `objc2` and `block2`: MIT. The generated crates: Zlib OR Apache 2.0 OR MIT |
| Size | Sources of 0.2 to 5.1 MB each, most of it generated and gated by features; only the features named in `Cargo.toml` are built. They bring `objc2-encode`, `dispatch2`, `bitflags` and `libc` |
| Platforms | macOS only here |
| Security | They call into the system frameworks the provider must use anyway. Every `unsafe` call is in `src/accessibility.rs`, inside the product's allowlist entry |
| Test strategy | The logic is tested against the double without them. The module itself is exercised at the author's gate: ten applications enumerated and focused, a minimised window restored, a revoked permission reported as degraded |
| Replacement cost | One module, `src/accessibility.rs`, about 930 lines |

| Field | `signal-hook-registry` 1.4.9, through `tokio`'s `signal` feature on this crate's `tokio` line |
|---|---|
| Behaviour | Registers the `SIGTERM` handler `tokio::signal::unix` listens through, so the provider says goodbye before it exits |
| Why not the standard library | Rust's standard library cannot handle a signal, and `tokio`'s own signal support is built on this crate |
| Maintenance | Maintained with `signal-hook`, widely used as `tokio`'s only signal backend |
| Licence | MIT OR Apache 2.0 |
| Size and platforms | Small, Unix; it brings only `libc` and `errno`, both already in the lock |
| Security | Registers one handler, for `SIGTERM`, in this process |
| Test strategy | The goodbye path is tested through `serve_session_until` with a stand in for the signal; the signal itself at the gate |
| Replacement cost | One function in `src/main.rs`; without it the provider ends without a goodbye |

| Field | `libc` 0.2.191, macOS only, default features off |
|---|---|
| Behaviour | The declaration of `proc_pidinfo` and `proc_bsdinfo`, from which a process's start time is read as its launch identity, and of `dlsym`, which finds the constants macOS has from 27.3 only |
| Why not the standard library or the platform alone | Rust's standard library has no binding for it, and declaring the structure by hand would mean a hand checked layout of 136 bytes; `libc` is the standard source of such declarations |
| Maintenance | Maintained by the Rust project |
| Licence | MIT OR Apache 2.0 |
| Size and platforms | Already in the lock through the Objective C bindings and `tokio`; no new package, only this crate's dependency on it |
| Security | Two calls, neither needing a permission: one reads one process's start time, the other looks up two constants by fixed names; the `unsafe` blocks are in `src/accessibility.rs` |
| Test strategy | The main thread harness checks every listed application has an identity, that the process's own is non zero and stable, and that no process gives zero, and that the constants are found exactly from macOS 27.3 |
| Replacement cost | Two functions in `src/accessibility.rs` |

Features unify across the workspace, so `tokio` builds with `signal` for
every crate that uses it.

### Tests

`tests/provider/` holds 83 tests over the double: enumeration, filtering,
coalescing, change publishing, focus, degraded status, bounds, the session
against the daemon double, and the provider contract suite, which passes in
double backed mode. They were written first and seen failing against empty
modules: 57 of the first 62 failed, and the 5 that passed check fixed values
only. The 13 added for the independent test's findings failed first too,
and so did the 5 added for its retest and the 2 for its second retest (one
of them a unit test in `src/provider_session.rs`).

(14 December 2026, T10a: 7 more in `tests/provider/daemon_wait.rs`, written
first. 5 failed against a session that did not wait; the one on a refused
hello passed, as nothing retried a hello yet, and failed against a planted
retry of the hello; the one on the standard values checks fixed values only.)

(14 December 2026, T10a test round 1: the wait ended line's assertions were
added to four of those tests and failed against an empty line before it was
written.)

`tests/main_thread_accessibility.rs` is its own harness, so it runs on the
main thread and exercises `src/accessibility.rs` on every build machine,
untrusted: reads refused as the permission missing, every application given
a launch identity, a wake from another thread, and memory held flat over
5,000 passes of every call. Before the
pools it grew 178 MB over those passes; after, under 200 kB, against the
1 MB the harness allows.

`tests/independent_adversarial_probes.rs` is the independent tester's, and
all 42 of its tests pass.

### Left for the author's gate

- Sign the executable with the identifier
  `io.github.thescottbot.tfii-provider-macos-windows` (WD12) and grant it
  Accessibility in System Settings.
- With at least ten regular applications open, the providers list shows the
  provider healthy and every titled standard window, and focusing each one
  brings it to the front, a minimised one restored. A minimised Firefox
  window stays listed, and is restored and raised by focusing it; record the
  subrole Firefox reports once it is restored.
- Revoking the grant turns the provider degraded with `permission_missing`
  within one resync, and every window is withdrawn.
- Firefox, Discord or another page that retitles constantly stays at most one
  update a second.
- Minimum macOS version (WD11).
- The `LaunchAgent` that runs it is WE10's.
