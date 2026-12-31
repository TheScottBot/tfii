# Testing: tfii-provider-macos-windows

From inside this directory:

```sh
cargo test --locked
```

| Suite | What it covers |
|---|---|
| `tests/provider` | the provider against the daemon double of the provider contract suite, with the Accessibility layer behind a test double: enumeration, coalescing, the publishing rule, focus, degraded status, applications allowed one at a time, asking for the permission, bounds, the session, and waiting for a daemon not yet listening at the start |
| `tests/independent_adversarial_probes.rs` | independent probes of timing, bounds and session ends |
| `tests/main_thread_accessibility.rs` | the Accessibility module on the main thread; with no grant it sees the permission missing, and macOS says that no application is allowed |

The real Accessibility interface cannot be granted to a test runner, so the
logic is tested against the double, and the module itself at the author's
gate. No test asks macOS for the permission: the double counts the requests,
and the module's own tests only build what the request would carry.

## Applications chosen one at a time

Seen on macOS 27.3.1 on 30 December 2026, with a small test program and not
with this provider:

- with chosen applications only, macOS calls the process trusted, reading and
  watching a chosen application works, and every other one refuses both;
- an application comes to the front on request with no permission;
- asking shows no dialog, but lists the program under Recently Requested,
  behind the plus button in System Settings.

Not yet seen: this provider itself with chosen applications, an application
running out "until tomorrow", or either before macOS 27.3.

## Author gates

WE7: on the author's Mac, windows from at least ten applications found and
focused, a minimised window restored, and a revoked permission shown as
degraded; on macOS 27.3, with one application chosen, that application's
windows and the names of the others listed, and one allowed and then removed
while the provider runs (T84); and the subrole Firefox reports after a restore (T7a).
