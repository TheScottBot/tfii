# macOS packaging

The release build, signing, LaunchAgents, installer and uninstaller for
macOS (WE10). Everything installs for the current user, under their own
folders, and needs no administrator rights. POSIX sh throughout.

## Building a release

```sh
sh packaging/macos/build-release.sh
```

builds `tfiid`, `tfii`, `tfii-provider-macos-windows` and
`tfii-browser-native-host` with cargo and the panel with SwiftPM, all for
release with warnings as errors, checks that the panel links only the release
Rust library, and calls `assemble-release.sh`, which writes
`tfii-macos-release` under `CARGO_TARGET_DIR` (or `target`):

- `bin/`, the four executables;
- `tfii.app`, the panel: `Contents/Info.plist` from
  `products/tfii-panel/AppBundle/Info.plist`, the executable in
  `Contents/MacOS`, and SwiftPM's `TfiiPanel_TfiiPanelModel.bundle` whole in
  `Contents/Resources`, where `Bundle.module` looks for it in an app; without
  it the panel stops at launch;
- `.tfii-assembly`, a marker with fixed text. The output folder is replaced
  whole on each assembly, so `assemble-release.sh` replaces only a folder
  that is new, empty, or holds this marker and nothing but `bin` (only the
  four executables) and `tfii.app`; any other folder named by `--output` is
  refused and left alone. A release folder assembled before the marker
  existed is refused once: remove it by hand.

Each is signed with `codesign --force --sign IDENTITY --identifier IDENTIFIER`:

| Artefact | Identifier |
|---|---|
| `tfiid` | `io.github.thescottbot.tfiid` (WD12) |
| `tfii-provider-macos-windows` | `io.github.thescottbot.tfii-provider-macos-windows` (WD12) |
| `tfii-browser-native-host` | `io.github.thescottbot.tfii-browser-native-host` (WD12) |
| `tfii.app` | `io.github.thescottbot.tfii-panel` (WD12), from its Info.plist |
| `tfii` | `io.github.thescottbot.tfii`, following WD12's pattern; awaiting the author |

The identity defaults to WD12's self signed certificate,
`The Front Buttons Signing`, which must be in the login keychain; the first
signing with it may ask once to use its key. With it, macOS keys each grant
to the identifier and the certificate, so a rebuild keeps its grants (WF7,
experiment 4). `--identity -` signs ad hoc instead, as the tests and
continuous integration do, since the certificate is only on the author's
Mac; an ad hoc grant lasts for one exact build. No hardened runtime or
entitlement is asked for, as the specification names neither.

## Installing

```sh
sh packaging/macos/install.sh --dry-run
sh packaging/macos/install.sh
```

From the release folder (`--from` to name another), the installer:

1. checks every executable's and the panel's signature and identifier, the
   resource bundle, that the panel's folder is `/Applications` or
   `~/Applications` (the default; `--applications-folder` chooses), that no
   other app stands where the panel goes, and that each LaunchAgent's path
   can be written, all before changing anything, so a refused install leaves
   a running install running;
2. stops the LaunchAgents if they are running;
3. copies the executables into `~/Library/Application Support/tfii/bin`,
   each beside its final name first and then moved into place;
4. places `tfii.app` in the Applications folder, stopping a copy running
   from there first, and removes one an earlier install put in the other
   Applications folder;
5. writes `io.github.thescottbot.tfiid.plist` and
   `io.github.thescottbot.tfii-provider-macos-windows.plist` in
   `~/Library/LaunchAgents`: each runs its executable with no arguments, at
   load and so at every login (`RunAtLoad`), kept running and restarted by
   launchd with its default throttling (`KeepAlive`, section 15, WD2), and
   sends standard error, where both write their structured lines, to
   `~/Library/Logs/tfii/EXECUTABLE.log`; each is checked with `plutil -lint`;
6. loads both with `launchctl bootstrap gui/UID`;
7. runs the installed `tfii-browser-native-host register`, which writes a
   native messaging manifest for each supported browser present, naming the
   installed host; the folders it creates are recorded even when it fails,
   so the uninstaller can remove them.

It records every folder it creates, and where it placed the panel, in
`~/Library/Application Support/tfii/install-receipt`. Running it again
replaces what it installed and leaves the same result. It prints the steps
that are the user's: opening the panel, granting Accessibility, choosing
Start at login in the panel's menu, adding the `bin` folder to PATH for the
command line, and loading the browser extension. It never changes a privacy
setting; [docs/TROUBLESHOOTING.md](../../docs/TROUBLESHOOTING.md) explains
the grants.

## Uninstalling

```sh
sh packaging/macos/uninstall.sh --dry-run
sh packaging/macos/uninstall.sh
```

In reverse: stops and removes both LaunchAgents, runs the installed native
host's `unregister`, stops and removes the panel (refusing if the bundle in
its place has another identifier, and leaving a link there, and what it
points to, alone), removes the executables, the two logs and the socket and
lock the daemon leaves, then the receipt, and then each folder the receipt
names, innermost first and only when empty. A file of the user's own in
`~/Library/Application Support/tfii`, such as a theme, is kept, and the
folder named; the panel's settings are kept too. It prints what is left to
the user: removing the Accessibility entries with the minus button (WF14),
a Login Items entry for the panel, and the panel's settings file.

If a step fails, such as `unregister` when a manifest folder cannot be
written, it says so, carries on with every other step, and exits with a
failure, keeping the native host and the receipt; once the cause is fixed,
running it again finishes. Running it again after a complete uninstall
changes nothing.

The receipt is a plain file in the user's folder, so both scripts trust it
only for what the installer writes: a `panel` line is acted on only when it
names `/Applications/tfii.app` or `~/Applications/tfii.app`, and a `folder`
line only when it names one of the installer's own folders or their parents
below the home folder, or a browser's `NativeMessagingHosts` folder (or a
folder holding one) under `~/Library/Application Support`. A line with an
empty, `.` or `..` component is never acted on, nor a `folder` line whose
path below the home folder passes through a symbolic link; a linked
`~/Applications` is still used for the panel, as the installer accepts it.
Any line refused is ignored and reported. Trailing slashes on HOME are
dropped first, so every path is written one way.

## Tests

`tests/test-packaging.sh`, run by the checks stage `macos-packaging`
(TESTING.md at the root), assembles a release from the debug executables and
a stand in panel, signed ad hoc, and installs into and uninstalls from a
fresh temporary home folder per test. launchctl is replaced by
`tests/fake-launchctl.sh`, which keeps the loaded labels in files, and a
tripwire takes its place on PATH, so nothing reaches launchd. The tests
cover: every identifier and signature; the resource bundle's place; the
default identity; each LaunchAgent's keys, its lint and its bootstrap into
the user's domain; the native messaging manifest written and removed;
installing twice; dry runs printing every action and changing nothing;
refusing a panel outside an Applications folder, a missing release, a wrongly
signed executable and a planted bad path, each with nothing changed; the
home folder exactly as it was after uninstalling, including what a daemon
leaves; the user's own files kept; uninstalling twice; a failed
`unregister` reported while everything else is still removed, and a second
run finishing; refusing to remove
another app; that no script names a tool that changes a privacy setting; and
that the real launchctl was never run; a home folder and the scripts
reached through a linked folder, as macOS's own temporary folders under
`/var` are; and refusing to assemble into a folder that is not an earlier
assembly: a user's folder, an unmarked one shaped like an assembly, or a
marked one holding a file of another's. The suite ignores SIGPIPE, as git does for the hook that runs it,
and the stage stops each suite after 600 seconds
(`TFII_PACKAGING_TIME_LIMIT_SECONDS`), so a hang fails fast. The same stage runs
`tests/probe-packaging-t10.sh`, the edge cases found in testing: home folder
names holding spaces, quotes, parentheses and brackets; another app where the
panel goes refused before anything changes; tampered receipts; linked
Applications folders and panels; failed bootstraps, registrations and
removals each leaving a state a second uninstall cleans; and dry runs over an
install. The stage `macos-release` builds the
real release ad hoc in continuous integration.

## Decisions the specification does not settle

Taken for T10 and awaiting the author:

- The command line client's identifier, `io.github.thescottbot.tfii`: WD12
  lists four executables and gives each its own identifier, but not `tfii`.
- The app bundle's name. The file is `tfii.app`; its `CFBundleName`, set in
  `products/tfii-panel/AppBundle/Info.plist`, is `The fuck is it?`. System
  Settings lists an app by its bundle name, so its Accessibility entry is
  expected to read `The fuck is it?`, beside `tfii-provider-macos-windows`;
  which name it shows is for the author to confirm at the WE10 gate.
- The executables' folder, `~/Library/Application Support/tfii/bin`, as The
  Front Buttons installs its own, needing no administrator rights; the
  command line client is not put on PATH.
- The panel's login start is left to its own Start at login, recorded as
  deviation DM1 in [IMPLEMENTATION_DEVIATIONS.md](IMPLEMENTATION_DEVIATIONS.md).
- The user's own files in `~/Library/Application Support/tfii` are kept by
  the uninstaller, and so are the panel's settings, in
  `~/Library/Preferences/io.github.thescottbot.tfii-panel.plist`; the
  uninstaller names both.
