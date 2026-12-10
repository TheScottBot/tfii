# Actual contract evaluation: tfii-cli

The Plan stage record for the command line client. Shared facts are in
`shared/docs/evaluation/ACTUAL_CONTRACT_EVALUATION.md`.

## Items this product owns

| Item | Where read or run | State on 10 December 2026 |
|---|---|---|
| Name collisions for `tfii` (WD1) | Shared record, section 3 | Run: nothing answers to `tfii` on this Mac |
| Machine output from schema types (section 12) | Shared record, section 7 | Read: Rust types from `typify`; adjacent tagging not yet probed |

Nothing else in section 12 depends on an external interface; the CLI speaks
only the protocol.
