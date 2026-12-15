# Testing: tfii-provider-win32-windows

From inside this directory:

```sh
cargo test --locked
```

| Suite | What it covers |
|---|---|
| `tests/provider` | the provider with the Win32 layer behind a test double (`tests/provider/double.rs`): one test per exclusion of the publishing rule, tfii's own windows included, and per exception to it, application naming, Store frames, anchors, enumeration and resync, a title gained after creation, signals and their bounds, coalescing, focus with restore and confirmation, a window the target owns in front, `foreground_refused`, the elevated mark and `elevated_target`, degraded status, and the structured lines; and, on Unix, where the daemon double listens, the shared contract suite and the session itself |

On Windows the contract suite and session tests are not built, since the
daemon double listens on a Unix socket until WD15's named pipe exists; the
rest run in continuous integration's Windows job, which also runs clippy
over the Win32 layer.

The Win32 layer itself is not exercised by any test here: it is checked by
clippy for `x86_64-pc-windows-msvc`, and its behaviour at the author's gate.

## Author gates

WE11: on the author's Windows machine, windows from at least ten
applications found and focused, and a minimised window restored. The open
questions in `docs/evaluation/ACTUAL_CONTRACT_EVALUATION.md` are answered
there too.
