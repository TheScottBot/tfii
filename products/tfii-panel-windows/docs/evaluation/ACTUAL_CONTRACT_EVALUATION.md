# Actual contract evaluation: tfii-panel-windows

The Plan stage record for the Windows panel. Shared facts are in
`shared/docs/evaluation/ACTUAL_CONTRACT_EVALUATION.md`. Written on 1 January
2027, after the part that needs no window was built, from what the repository
already records; nothing was read or run again for it.

| Item | Where it is recorded | State |
|---|---|---|
| Panel technology (WD17) | Specification, section 16; spike S1 in the shared record | Decided: C# and WinUI 3 |
| The default trigger, the double tap and the clash table (WD18) | Specification, sections 13 and 17, experiment 12 | Decided; an elevated application in front, and the panel coming to the front, wait on the rerun |
| The pipe and the check of its server (WD15) | Specification, section 11; `shared/protocol/TRANSPORT.md` | Decided, built and tested on Windows in CI |
| Lending the foreground (WD23) | Specification, section 9 | Decided and built; the lent right itself waits on the rerun of experiment 10 |
| Toolchain and packages | `global.json`, `Directory.Packages.props` and the lock files | Pinned exactly |
| The part with no window (T12a) | `WORK_TRACKER.md`, T12 | Complete, 16 December 2026 |
| The WinUI 3 window, tray icon and Narrator (T12b) | `WORK_TRACKER.md`, T12 | Not started: needs the Windows machine |
