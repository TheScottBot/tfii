# Testing: tfii-provider-macos-windows

From inside this directory:

```sh
cargo test --locked
```

| Suite | What it covers |
|---|---|
| `tests/provider` | the provider against the daemon double of the provider contract suite, with the Accessibility layer behind a test double: enumeration, coalescing, the publishing rule, focus, degraded status, bounds, the session, and waiting for a daemon not yet listening at the start |
| `tests/independent_adversarial_probes.rs` | independent probes of timing, bounds and session ends |
| `tests/main_thread_accessibility.rs` | the Accessibility module on the main thread; with no grant it sees the permission missing |

The real Accessibility interface cannot be granted to a test runner, so the
logic is tested against the double, and the module itself at the author's
gate.

## Author gates

WE7: on the author's Mac, windows from at least ten applications found and
focused, a minimised window restored, and a revoked permission shown as
degraded; and the subrole Firefox reports after a restore (T7a).
