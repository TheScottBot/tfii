# Actual contract evaluation: tfii-panel

The Plan stage record for the search panel. Shared facts are in
`shared/docs/evaluation/ACTUAL_CONTRACT_EVALUATION.md`.

## Items this product owns

| Item | Where read or run | State on 10 December 2026 |
|---|---|---|
| Global monitor permission (section 13, Appendix A, WR15) | Shared record, section 5; SDK `NSEvent.h` read by the agent | Read: the header says Accessibility for key related events; WWDC19 701 says listen only keyboard monitoring needs Input Monitoring. Unsettled until experiment 7 |
| Non activating panel taking typing at once | Shared record, section 5 | Read: pieces documented, combination not; prototype needed |
| Secure Keyboard Entry (WF6) | `shared/docs/evaluation/reading/apple.md` section 6 | Read: keyboard input is not echoed to monitors; modifier only events not addressed |
| Swift types from the schema (section 3, WD3, WD5) | Shared record, section 7, finding WF9 | Read and probed: no strict generator; decision D1 open |
| Build without Xcode | Shared record, section 1 | Read: only the Command Line Tools are installed; `swiftc` works, `xcodebuild` does not |
| Experiment 7 | Shared record, section 8 | Not done: needs the author |
