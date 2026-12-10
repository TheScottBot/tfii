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
