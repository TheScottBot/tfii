# tfiid

The tfii daemon (sections 4 to 7, 11 and 15 of the specification): it holds
the registry of open Things in memory, answers searches, and is the one
socket every provider and consumer talks to. It reads and focuses nothing
itself, so it needs no permission, and it never starts a process: every
provider it owns runs under its own LaunchAgent (WD2).

## Layout

- `crates/registry`: the store, identity, lifecycle, associator and change
  feed; pure, `#![forbid(unsafe_code)]`.
- `crates/search`: the index, query grammar, ranking and context lines;
  pure, with the fuzzy matcher of WD8.
- `crates/ipc`: the socket server, peer checks and sessions.
- `src`: the composition root and the executable.

## Building

From inside this directory, with the workspace's pinned toolchain:

```sh
cargo build --locked --release
```

The executable is `tfiid`. It takes no arguments: it listens on
`~/Library/Application Support/tfii/socket/tfiid.sock`, as
`shared/protocol/TRANSPORT.md` fixes, and writes one JSON object per line to
standard error, which its LaunchAgent sends to
`~/Library/Logs/tfii/tfiid.log`. It is installed and started by
`packaging/macos/install.sh`.

Its configuration is built in memory until the configuration file's format
is settled (section 15): the owned providers are `macos-windows` and
`win32-windows`, each a single instance, and the browser bridge is enabled.

## Where it came from

Written for WE3 (registry), WE4 (search) and WE5 (the server), from the
specification. The Plan stage record is
`docs/evaluation/ACTUAL_CONTRACT_EVALUATION.md`.
