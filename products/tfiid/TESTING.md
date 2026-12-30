# Testing: tfiid

Every suite runs from inside this directory, or from the root as the checks
stage `rust-tests` runs the workspace.

| Suite | Command | What it covers |
|---|---|---|
| Registry | `cargo test --locked -p tfiid-registry` | the store, sessions and epochs, snapshot reconciliation and its bounds, the parent tree, aliases, the associator and the change feed, with property tests and independent probes |
| Search | `cargo test --locked -p tfiid-search` | the query grammar, matching, ranking, context lines (with a positioned Thing's place and neighbours: its rank among held siblings with no trace of a gap in the raw positions, no place when alone, a blank titled sibling counted, a collapsed one not, same titled tabs with the same neighbours told apart, nearest held sibling either side, a tab never reported passed over, ties by id, a missing or blank side left out, other parents, providers and unpositioned siblings ignored, the line after a rename, add, move or removal, the 64 characters of the neighbours' part shared by their titles, a long application name taking none of them, no space before an ellipsis, and its bound), recency and collapse; `search_latency` is a benchmark run in release by hand |
| IPC | `cargo test --locked -p tfiid-ipc` | peer and socket checks, hello and line handling, bounds, provider sessions and restarts, subscriptions and filtered subscriptions, focus and consumer operations, the provider process id in the `providers` result (`provider_process_ids.rs`: filled from the transport's read through a listener double, left out on the Unix socket and for a consumer at protocol 0.1), a Thing's position (`thing_positions.rs`: the place and neighbours in the search line, the line following a neighbour renamed, added, moved or removed through provider changes, and the position left out of list, search, get and a subscription's snapshot for a consumer at protocol 0.2), the provider contract suite against the server; and which program a provider is (`provider_programs.rs`: each doubt refused and counted, a consumer never asked, a slow check holding up no one) |
| Composition | `cargo test --locked -p tfiid` | the composed daemon end to end, that it never starts a process, the signing identifier of each provider against the packaging scripts, its log lines, and `listening_and_storage.rs` (WE10) |

`tests/listening_and_storage.rs` runs the real `tfiid` executable as its
LaunchAgent would, with only `HOME` and `TMPDIR` pointed at a scratch folder:

- it holds no Internet socket, checked with `lsof`, which is first shown to
  list the daemon's own Unix socket and, in its own test, a planted loopback
  listener;
- after a session in which a provider published a Thing and a consumer
  listed and searched, no file under the scratch home holds the Thing's
  title or the query, only the socket and its lock remain, and the log holds
  neither; its scan is shown to find a planted title.

Both were seen to fail against a daemon planted with a loopback listener and
a file write. The daemon is held in a `SpawnedChild`, so a failing assertion
stops it too: `a_daemon_running_when_its_test_panics_is_stopped` panics with
the daemon running and finds it gone, and failed before the guard (T21). The
IPC probes that run their own test binary as a child hold it the same way. They run on macOS only, where `lsof` is.

The nightly workflow runs Miri over the search crate's query grammar and
context lines, and fuzzes `parse_query` (`crates/search/fuzz`).

## Author gates

Idle CPU and memory against Appendix A (section 19), measured with the
window provider running on the author's Mac, as part of WE10's gate.
