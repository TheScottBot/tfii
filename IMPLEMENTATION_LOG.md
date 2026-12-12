# Implementation log

Phase status for `docs/SPECIFICATION.md`, section 18. A phase is Complete only
after the author reproduces its automated criteria on a clean machine and
clears its author gate (datum Stage three).

| Phase | Status | Notes |
|---|---|---|
| WE1: workspace and checks | In progress | Workspace, repository checks, duplicate code detector, macOS panel skeleton and CI written, every planted violation recorded, the last (a hand edit to a generated type) during WE2; waits on CI going green and the author's reproduction |
| WE2: protocol schema and codec | In progress | Schema, generator, codec, version negotiation and fuzz target written and tested; fuzz run (20 million inputs, no crash) and Miri recorded; waits on the author's confirmation of the bounds, and CI |
| WE3: registry | Not started | Experiment 5's anchor part is still open |
| WE4: search | Not started | |
| WE5: IPC server, client library and supervision | Not started | Windows transport waits on WD15 and experiment 11 |
| WE6: command line interface | Not started | |
| WE7: macOS window provider | Not started | |
| WE8: browser bridge | Not started | Includes the TypeScript project (revision 14); Windows manifests wait on experiment 14 |
| WE9: macOS search panel | Not started | |
| WE10: macOS packaging, signing and documents | Not started | |
| WE11: Windows window provider | Not started | Waits on experiments 9 and 10 |
| WE12: Windows search panel | Not started | Waits on WD17, WD18 and experiment 12 |
| WE13: Windows packaging and documents | Not started | Waits on WD19 and experiment 13 |
