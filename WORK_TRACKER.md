# Work tracker

Every task that can be worked on, with who holds it. Phases are those of
`docs/SPECIFICATION.md`, section 18; status per phase is in
`IMPLEMENTATION_LOG.md`.

## How items move

1. The coordinator assigns a Ready item to one development agent.
2. The agent signs **claimed**, works only inside the item's files, and signs
   **dev complete** with what it ran, or **blocked** with the blocker.
3. The coordinator starts a separate test agent, which signs **testing**, then
   **test complete** or **test failed** with its findings.
4. Findings go back to the original development agent, which fixes them and
   signs **dev complete** again; the test agent retests.
5. The coordinator verifies, signs **complete**, and commits.

An agent edits only its own item's section here, and only the files the item
lists. Shared files (the workspace manifest, `repository_rules.rs`,
`generated_drift.rs`, `.jscpd.json`, CI, the records, the specification and
this file's summary table) belong to the coordinator; an agent that needs one
changed says so in its signature. Signatures read `date, agent: state, note`.

## Summary

| Item | Work | Depends on | Owner | Status |
|---|---|---|---|---|
| T1 | WE3: registry | WE2 | | Ready |
| T2 | WE4: search | WE2 | | Ready |
| T3 | Swift protocol types from `tfii-swift-codegen` (D1, part of WE9) | WE2 | | Blocked: B1 |
| T4 | Panel core: double tap detector and trigger parsing (part of WE9) | | | Blocked: B1 |
| T5 | WE5: IPC server, client library, contract suite | T1 | | Waiting |
| T6 | WE6: command line interface | T5 | | Waiting |
| T7 | WE7: macOS window provider | T5 | | Waiting |
| T8 | WE8: browser bridge | T5 | | Waiting; TypeScript packages need approval; Windows parts need experiment 14 |
| T9 | WE9: rest of the macOS panel | T3, T4, T5 | | Waiting |
| T10 | WE10: macOS packaging, signing and documents | T6 to T9 | | Waiting |
| T11 | WE11: Windows window provider | T5, experiments 9 and 10 | | Waiting: Windows machine |
| T12 | WE12: Windows panel | T5, WD17, WD18, experiment 12 | | Waiting: Windows machine |
| T13 | WE13: Windows packaging | T11, T12, WD19, experiment 13 | | Waiting: Windows machine |
| C1 | WE1: CI green on a pushed branch | | coordinator | Blocked: B2 |
| C2 | WE2: author confirms the bounds | | coordinator | Blocked: B3 |

## Blockers

| Blocker | Blocks | Needs |
|---|---|---|
| B1 | T3, T4 | Swift tests cannot build with the Command Line Tools alone: swift-testing lacks its macro plugin and XCTest is absent. Full Xcode, or approval of executable check targets instead of a test framework |
| B2 | C1 | Approval to push, so CI runs |
| B3 | C2 | The author's confirmation of the proposed bounds (Plan record, section 11) |

## Items

### T1: WE3 registry

Files: `products/tfiid/crates/registry/` only.

### T2: WE4 search

Files: `products/tfiid/crates/search/` only.

### T3: Swift protocol types

Files: `shared/rust/tfii-swift-codegen/`, `products/tfii-panel/Sources/TfiiProtocol/`,
`products/tfii-panel/Tests/TfiiProtocolTests/`.

### T4: Panel core

Files: `products/tfii-panel/Sources/TfiiPanelCore/`,
`products/tfii-panel/Tests/TfiiPanelCoreTests/`.
