# tfii

The command line client (section 12, WE6): a thin client over the protocol,
with no logic the daemon owns.

| Command | Does |
|---|---|
| `tfii list [QUERY]` | lists current Things, or those a filter query matches |
| `tfii search QUERY` | lists ranked results with context |
| `tfii focus ID`, `tfii focus --only-match QUERY` | focuses a Thing; by query only when exactly one matches, and lists the matches otherwise |
| `tfii providers` | lists providers, their sessions, status and degraded reasons |
| `tfii kinds` | lists registered kinds |
| `tfii watch [QUERY]` | streams changes from a snapshot, filtered by the daemon |
| `tfii summon` | opens `tfii://summon`, so the panel appears as if the trigger were pressed |

`--json` writes one JSON value per line, each a type of the protocol's
schema. Exit codes: 0 success, 1 failure, 2 usage, 3 not found, 4 ambiguous,
5 focus failed, 6 daemon unavailable, 7 panel unavailable. Human output
strips terminal control characters from anything a provider supplied.

## Building

From inside this directory:

```sh
cargo build --locked --release
```

The executable is `tfii`. `packaging/macos/install.sh` installs it in
`~/Library/Application Support/tfii/bin`, which is not on PATH unless added.

## Where it came from

Written for WE6, with `summon` from revision 20 and filtered `watch` from
revision 22. The Plan stage record is
`docs/evaluation/ACTUAL_CONTRACT_EVALUATION.md`.
