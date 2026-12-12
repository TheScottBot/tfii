# Implementation log

Phase status for `docs/SPECIFICATION.md`, section 18. A phase is Complete only
after the author reproduces its automated criteria on a clean machine and
clears its author gate (datum Stage three).

| Phase | Status | Notes |
|---|---|---|
| WE1: workspace and checks | Awaiting reproduction | Workspace, repository checks, duplicate code detector, macOS panel skeleton and CI written, every planted violation recorded, the last (a hand edit to a generated type) during WE2; CI green on macOS and Windows on 12 December 2026; waits on the author's reproduction on a clean machine; trunk based git hooks, the shared checks script and the commit message check added on 12 December 2026 (T15), with Swift tests now in CI and every cargo stage locked |
| WE2: protocol schema and codec | Awaiting reproduction | Schema, generator, codec, version negotiation and fuzz target written and tested; fuzz run (20 million inputs, no crash) and Miri recorded; bounds accepted by the author; CI green on 12 December 2026 |
| WE3: registry | Awaiting reproduction | Store, sessions and epochs, id encoding, snapshot reconciliation with bounds and eviction, parent tree, alias rules, associator and change feed written; 153 tests including an independent suite of random runs, after three rounds of independent findings; experiment 5's anchor part is still open |
| WE4: search | Awaiting reproduction | Query grammar, frizbee index, ranking with the D2 tier, context lines, recency and WD7 collapse written; 97 tests after two rounds of independent findings; p95 under 1 ms at 5,000 Things against 20 ms; grammar fuzzed |
| WE5: IPC server, client library and supervision | Not started | Windows transport waits on WD15 and experiment 11 |
| WE6: command line interface | Not started | |
| WE7: macOS window provider | Not started | |
| WE8: browser bridge | Not started | Includes the TypeScript project (revision 14); Windows manifests wait on experiment 14 |
| WE9: macOS search panel | Not started | |
| WE10: macOS packaging, signing and documents | Not started | |
| WE11: Windows window provider | Not started | Waits on experiments 9 and 10 |
| WE12: Windows search panel | Not started | Waits on WD17, WD18 and experiment 12 |
| WE13: Windows packaging and documents | Not started | Waits on WD19 and experiment 13 |
