# Implementation log

Phase status for `docs/SPECIFICATION.md`, section 18. A phase is Complete only
after the author reproduces its automated criteria on a clean machine and
clears its author gate (datum Stage three). Brought up to date with
WORK_TRACKER.md on 1 January 2027.

| Phase | Status | Notes |
|---|---|---|
| WE1: workspace and checks | Awaiting reproduction | Workspace, repository checks, duplicate code detector, macOS panel skeleton and CI written, every planted violation recorded, the last (a hand edit to a generated type) during WE2; CI green on macOS and Windows on 12 December 2026; waits on the author's reproduction on a clean machine; trunk based git hooks, the shared checks script and the commit message check added on 12 December 2026 (T15), with Swift tests now in CI and every cargo stage locked |
| WE2: protocol schema and codec | Awaiting reproduction | Schema, generator, codec, version negotiation and fuzz target written and tested; fuzz run (20 million inputs, no crash) and Miri recorded; bounds accepted by the author; CI green on 12 December 2026 |
| WE3: registry | Awaiting reproduction | Store, sessions and epochs, id encoding, snapshot reconciliation with bounds and eviction, parent tree, alias rules, associator and change feed written; 153 tests including an independent suite of random runs, after three rounds of independent findings; experiment 5's anchor part is still open |
| WE4: search | Awaiting reproduction | Query grammar, frizbee index, ranking with the D2 tier, context lines, recency and WD7 collapse written; 97 tests after two rounds of independent findings; p95 under 1 ms at 5,000 Things against 20 ms; grammar fuzzed |
| WE5: IPC server, client library and supervision | Awaiting reproduction | Built and tested (T5), with the Windows transport on Windows CI (T24), filtered subscriptions (T20), later bounds (T61, T77, T79) and the check of a provider's program on macOS (T78); the author froze the Thing and protocol contracts on 13 December 2026 |
| WE6: command line interface | Awaiting reproduction | Built and tested (T6), with `summon`; it refuses on Windows until WE13 |
| WE7: macOS window provider | Author gate outstanding | Built and tested (T7, T57, T84) and in the published releases; the gate in TESTING.md is not recorded as cleared |
| WE8: browser bridge | Author gate outstanding | Built and tested (T8, T28, T70, T71, T76, T78) and in use with Firefox on the Mac; experiment 5, and experiment 14 with the Windows part of the gate, are outstanding |
| WE9: macOS search panel | Author gate outstanding | Built and tested (T4, T9, T14, T19, T37 to T40) and in the published releases; the gate in TESTING.md is not recorded as cleared |
| WE10: macOS packaging, signing and documents | Author gate outstanding | Built and tested (T10), published with Homebrew (T81); a signed install over an earlier one and a restart passed on 19 December 2026; a fresh install and uninstall, and the two gates of T84, are outstanding |
| WE11: Windows window provider | Author gate outstanding | Built and tested with a test double and on Windows CI (T11); the gate and the reruns of experiments 9 and 10 need the Windows machine |
| WE12: Windows search panel | In progress | The part that needs no window is complete (T12a); the WinUI 3 window, tray icon and Narrator (T12b) need the Windows machine |
| WE13: Windows packaging and documents | Not started | Needs the Windows machine, WE12 and the rerun of experiment 13 |
| WE14: drawn panel renderer and macOS presenter | Author gate outstanding | Built and tested (T17, T52, T53); keyboard use, a dead key, Chinese, Japanese or Korean input and the VoiceOver script are outstanding |
| WE15: drawn panel on Windows | Not started | Needs WE12 |
