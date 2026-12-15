# Testing: tfii-cli

From inside this directory:

```sh
cargo test --locked
```

| Suite | What it covers |
|---|---|
| `tests/exit_codes.rs` and `tests/independent_arguments_and_exit_codes.rs` | every exit code and the argument grammar |
| `tests/focus_by_query.rs` | focus by query refused when ambiguous, with the matches listed |
| `tests/lending_the_foreground.rs` | with a lender double, as on Windows: the foreground lent to the Thing's provider's process alone, after `providers.list` and just before `focus`; `focus` still sent when lending is refused, no process id is known, the Thing is unknown or the listing fails; without a lender, as on macOS, nothing but `focus` asked of the daemon |
| `tests/machine_output_against_the_schema.rs` and `tests/independent_machine_output.rs` | every command's machine output validated against its schema definition |
| `tests/human_output_and_terminal_safety.rs` and `tests/independent_terminal_safety.rs` | escape sequences and control characters in provider text printed safely |
| `tests/summon.rs` and `tests/independent_executable_and_summon.rs` | `summon` opens exactly `tfii://summon` through a test double of the link opener, and exits 7 when nothing answers |
| `tests/watch_with_a_filter.rs` and `tests/watch_with_a_filter_resubscribing.rs` | filtered watch |
| `tests/the_tfii_executable.rs`, `tests/independent_daemon_conversations.rs`, `tests/independent_doubles.rs` | the real executable against a scripted daemon |

A test that keeps the executable running, such as `watch` stopped by a
signal, holds it in a `SpawnedChild` (shared/TESTING.md), so a failing
assertion stops it too; the rest run it to completion (T21).

There is no author gate of its own; it is exercised at WE9's.
