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

## Updates during WE6 (12 December 2026)

| Item | Where read or run | State on 12 December 2026 |
|---|---|---|
| Machine output from schema types (section 12) | `tests/machine_output_against_the_schema.rs` | Run: every command's output validated against its definition in the schema file by `jsonschema`, including the adjacently tagged `not_focusable` alternative of `Focusability` from the protocol's examples; the validator refuses an unknown field, a missing field and a title one character past its bound |
| The macOS link opener for `tfii summon` (section 13, The summon link) | `/usr/bin/open -h`, then run | Run on this Mac: `-u` opens its argument as a URL; with a scheme nothing claims, `open -u` prints that no application knows how to open the URL and exits 1 |
| The Windows link opener | Not read or run: no Windows machine here | Not built: how a Windows opener reports a link nothing answered is unchecked, so `summon` refuses loudly on Windows until it is checked beside the scheme registration of WE13 |
| A filter query on `watch` (section 12) | The schema's `changes.subscribe` | Read: since revision 22 (T20) the subscription takes an optional `query`, which the daemon parses and applies; `watch QUERY` sends the words joined, as search does, with each subscription, and a query the daemon refuses ends the watch with the usage code. The CLI never parses it (section 3) |
