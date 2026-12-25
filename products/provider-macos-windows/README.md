# tfii-provider-macos-windows

The macOS window provider (section 9, WE7): its own executable, with its own
signing identifier, so the Accessibility permission is granted to it alone
(WD2, WD12). It lists regular applications' windows through Accessibility,
watches them through observers with a periodic resync, publishes each
titled window to the daemon, and raises a window when asked to focus it.

It runs under its own LaunchAgent, `io.github.thescottbot.tfii-provider-macos-windows`,
which starts it at login and restarts it whenever it ends; the daemon never
starts it. Started beside the daemon's own LaunchAgent, it waits for the
daemon rather than ending at once: it is woken when the daemon's socket is
ready, looks every 5 seconds in case that was missed, and gives up after 30.
Meeting the daemon late is a normal start and writes nothing; giving up
writes why it waited, the attempts and the time. It writes one JSON object per line to standard error, never a
window's title, which the LaunchAgent sends to
`~/Library/Logs/tfii/tfii-provider-macos-windows.log`.

## Building

From inside this directory:

```sh
cargo build --locked --release
```

`packaging/macos/build-release.sh` builds it and signs it as
`io.github.thescottbot.tfii-provider-macos-windows`, and
`packaging/macos/install.sh` installs it and its LaunchAgent.

## Permission

Accessibility only. Without it the provider reports itself degraded with
`permission_missing` and publishes nothing; it checks again at each resync
and never prompts. docs/TROUBLESHOOTING.md says how to grant it, and what
to do when a grant shows as on but is refused (WF14).

## Where it came from

Written for WE7, from the specification and experiments 1 to 4 and 16. The
Plan stage record and WE7's development notes are
`docs/evaluation/ACTUAL_CONTRACT_EVALUATION.md`.
