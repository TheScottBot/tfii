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
Rust library, makes the app icon, and calls `assemble-release.sh`, which
writes `tfii-macos-release` under `CARGO_TARGET_DIR` (or `target`):

- `bin/`: `tfii` and `tfii-browser-native-host` bare, and `tfiid.app` and
  `tfii-provider-macos-windows.app`, the background bundles described below;
- `tfii.app`, the panel: `Contents/Info.plist` from
  `products/tfii-panel/AppBundle/Info.plist`, the executable in
  `Contents/MacOS`, and SwiftPM's `TfiiPanel_TfiiPanelModel.bundle` whole in
  `Contents/Resources`, where `Bundle.module` looks for it in an app; without
  it the panel stops at launch; and `AppIcon.icns` beside it;
- `.tfii-assembly`, a marker with fixed text. The output folder is replaced
  whole on each assembly, so `assemble-release.sh` replaces only a folder
  that is new, empty, or holds this marker and nothing but `bin` and
  `tfii.app`, with `bin` holding nothing but the four executables as plain
  files (as an assembly before the background bundles held them) and the two
  background bundles as folders, none a link; any other folder named by
  `--output` is refused and left alone. A release folder assembled before
  the marker existed is refused once: remove it by hand.

### The app icon

`make-app-icon.sh` draws the interrobang with the tray icon's own renderer,
`shared/rust/tfii-tray-icon`, in the Thyme theme's colours, active, as
Thyme's and Punchline's icons look: the crate's example `app_iconset` writes
one PNG for each image `iconutil` names up to the renderer's largest size,
256 pixels (16, 32, 128 and 256 points, and 16, 32 and 128 at 2x), and
`iconutil` packs them into `AppIcon.icns`. The 256 at 2x and both 512s are
left out, since the renderer stops at 256; macOS scales the largest image up
where it needs them. The icon is made at every build and never committed.
The tray icon itself is still drawn at run time; the app icon is a separate
file for Finder and System Settings (deviation DM2).

### The background bundles

The daemon and the window provider each run from an app bundle of their own,
so Privacy and Security, Accessibility shows the provider with the
interrobang icon rather than the generic one of a bare executable. Login
Items and Extensions, under Allow in the Background, still shows both with
the generic icon: it takes an entry's icon only from a parent app, which
needs a matching Team ID or the app registering the item itself (T10c,
decided against, as the provider's Accessibility grant would then most
likely move to the panel app, WD2):

```text
tfiid.app/Contents/Info.plist
tfiid.app/Contents/MacOS/tfiid
tfiid.app/Contents/Resources/AppIcon.icns
```

and the same for `tfii-provider-macos-windows.app`. Each bundle's
`CFBundleIdentifier` is the executable's WD12 identifier and its
`CFBundleName` the executable's name, so the entries keep their names;
`LSBackgroundOnly` is set, as neither has a window, menu or Dock icon; its
version and minimum macOS are the panel's. The bundle is signed whole with
the same identity and identifier. Its LaunchAgent runs the executable inside
it, `bin/tfiid.app/Contents/MacOS/tfiid`. The command line client and the
native host stay bare: a browser's manifest names the host's own path, and
the client is run from a terminal.

The LaunchAgents do not carry `AssociatedBundleIdentifiers`, the key that
would group both under the panel in Login Items. Apple's documentation of
the key requires the Team Identifier of the LaunchAgent's executable to
match the app's, and WD12's self signed certificate has no team (WF7); with
no team on either side, whether macOS associates them is undocumented, so it
is not relied on. Grouped, the two would also show the panel's name, and
switching the entry off would stop the daemon and the provider together
with no sign of which is which. Tried by hand on a real install, with the
key naming the panel, it changed nothing in Login Items.

Each is signed with
`codesign --force --options runtime --sign IDENTITY --identifier IDENTIFIER`:

| Artefact | Identifier |
|---|---|
| `tfiid.app` | `io.github.thescottbot.tfiid` (WD12) |
| `tfii-provider-macos-windows.app` | `io.github.thescottbot.tfii-provider-macos-windows` (WD12) |
| `tfii-browser-native-host` | `io.github.thescottbot.tfii-browser-native-host` (WD12) |
| `tfii.app` | `io.github.thescottbot.tfii-panel` (WD12), from its Info.plist |
| `tfii` | `io.github.thescottbot.tfii` (WD12) |

What it is signed with is the first of these that applies:

1. the certificate `--identity NAME` names, or none with `--identity -`,
   which signs ad hoc, as most of the tests and continuous integration do;
2. tfii's own certificate, `tfii Signing`, once `mise run signing:setup` has
   made one on this Mac (below);
3. WD12's self signed certificate, `The Front Buttons Signing`, which must
   be in the login keychain and is only on the author's Mac; the first
   signing with it may ask once to use its key.

With either certificate, macOS keys each grant to the identifier and the
certificate, so a rebuild keeps its grants (WF7, experiment 4). An ad hoc
grant lasts for one exact build. With no certificate and no `--identity`, the
build stops before it compiles and says what the choices are.

### A certificate of your own

```sh
mise run signing:setup      # or: sh packaging/macos/setup-signing.sh
```

Run it once. It asks for a new password twice, makes a self signed
certificate that can only sign code and lasts ten years, and puts it with its
key in a keychain of its own,
`~/Library/Keychains/tfii-signing.keychain-db`. From then on
`mise run refresh`, `mise run build` and `build-release.sh` sign with it, and
each asks for that password in the terminal. It is asked for and tried before
anything compiles, so a mistyped one costs nothing. A build with no terminal
to ask in stops at once; so does one mise runs side by side with another task.
Do not run two builds at once: one may lock the keychain while the other signs.

- **The key is open only while a build signs.** Whoever can sign with it can
  make a program macOS takes for tfii and gives tfii's grants to. So the
  keychain is unlocked as signing starts and locked as it ends, also when the
  build fails or is stopped, and it locks by itself after five minutes and
  when the Mac sleeps. Only `codesign` may use the key, and macOS refuses to
  export it.
- **The password is not left about.** No program is given it as an argument
  or in its environment, and it is never printed or written down. The build
  keeps it in memory while it compiles.
- **Nothing else changes.** No trust setting is changed, no administrator is
  asked for, and the keychain is not added to those macOS searches.
- **A second setup is refused**, since a new certificate would lose every
  grant given to tfii. To replace it, or if the password is forgotten, which
  nothing can recover, or if a setup was killed part way and left a keychain
  whose password nobody knows, remove it with
  `security delete-keychain ~/Library/Keychains/tfii-signing.keychain-db` and
  run the setup again. That is also how to go back to what the build signed
  with before. A copy of that file and its password sign on another Mac too.

Changing from one certificate to another, or from ad hoc to a certificate,
means granting Accessibility once more, with the old entries removed first:
see [docs/TROUBLESHOOTING.md](../../docs/TROUBLESHOOTING.md). The uninstaller
leaves the keychain and says so.

`--options runtime` is the hardened runtime. Without it, any program of the
same user could start the window provider or the panel with a library of its
own loaded, through `DYLD_INSERT_LIBRARIES`, and use its Accessibility
grant. With it, macOS loads only Apple's own libraries and those signed by
the same team, and no debugger can attach. No entitlement is asked for. The
assembly and the installer both refuse an artefact signed without the
hardened runtime, or with an entitlement, one built for more than one
architecture, since `codesign` describes one of them, and a bundle holding a
program other than the one it names.

WD12's certificate and the identifiers are the same as before, so an older
build signed with it, without the hardened runtime, still meets the requirement
a grant given to that certificate is keyed to. Installing replaces the
installed copies and building replaces `target/tfii-macos-release`; delete any
other old copy.

### Browsers besides Edge, Chrome and Firefox

```sh
mise run browser:add        # or: sh packaging/macos/browsers.sh add /Applications/NAME.app
mise run browser:list
mise run browser:remove IDENTIFIER
```

A native host signed with a certificate runs only for a browser it knows (WD6).
`browser:add` reads an app's signature, shows who Apple says signed it beside
what the app calls itself, and asks. It takes only an app signed with a
Developer ID and the hardened runtime that opens web pages and would find
tfii's manifest: one made from Firefox, or one made from Chromium that reads
Chrome's or Edge's folder, as Brave does. The other Chromium browsers read a
folder of their own, where tfii registers nothing, so adding them would do
nothing. At most eight can be added. An app signed to let other programs put
their own code in it is refused. tfii registers in a browser's folder only when
it is there, so if this Mac has no Chrome folder for Brave, or no Firefox folder
for a browser made from Firefox, `browser:add` says so and a yes makes it.

The choice is kept in `added-browsers.txt` in this folder, which git ignores.
Any program of yours could write that file, so it decides nothing. The build
reads it once, refuses a line that is not exactly right, shows every browser in
it and asks, after the keychain's password and before it compiles. It does not
ask when the installed native host has the same browsers, which it reads from
the host once macOS says the same certificate signed it, but the list is always
shown once the build is signed. Compare the teams with those `browser:add`
showed. The list is compiled into the host, and signed with it. With no browsers added there is no
question. A build with `--identity -` checks the file and does not ask, since a
host signed ad hoc checks no browser.

### What a build leaves out

No program of a release holds the path of the builder's home folder, of the
repository or of the folder it was built in. The Rust compiler writes the path of each source
file that can panic into the program, so `shared/rust/remap-builder-paths.sh`,
which `build-release.sh` uses, has it write `/tfii`, `/cargo`, `/rustup`,
`/target` and `/home` in their place. The panel is linked without its debugging records, which name every source and
object file. `build-release.sh` looks through everything it built and signs
nothing if a path is left.

## The Homebrew package

People with Homebrew and none of the tools above install a package of a signed
release (T81). It is a formula and not a cask, since Homebrew has macOS
quarantine what a cask downloads, and a quarantined app that Apple has not
checked does not open.

```sh
mise run release:package    # or: sh packaging/macos/package-release.sh
```

writes `tfii-VERSION-macos-arm64.tar.gz` and `Formula/tfii.rb` in
`tfii-macos-package`, beside the release folder, and prints the archive's
SHA-256. It publishes nothing. It refuses:

- a release signed ad hoc or by more than one certificate, or built for
  anything but Apple silicon;
- one whose native host has browsers added, which are the builder's own choice;
- one of another version than `Cargo.toml` and the panel's `Info.plist`, or a
  built extension of another version than `bridge-values.json`;
- a repository with anything not committed, a commit without the tag
  `vVERSION`, a release built from any other commit or from changed files, which
  `.tfii-source` in it records, and an extension built before that commit;
- a link, an empty folder, any file a release or the extension for Chromium does
  not have, and an extension with one missing;
- anything that holds the path of the builder's home folder or repository;
- a crate whose licence text is not known, or a program that holds a crate the
  lock file does not link.

`--test-package` lifts only the fourth of these. The package then has a version
ending in `-test`, says it is a test wherever a person would see it, and has a
formula that only this Mac can use.

What the package holds, and why:

- **The signed release, in an archive of its own.** Homebrew rewrites the
  library paths of programs it finds in a formula, and signs those again
  without a certificate. It does not look into an archive.
- **`tfii-setup`.** Homebrew installs a formula with the home folder closed to
  it, so a second command does what is left: it unpacks the release into a
  private temporary folder, runs `install.sh` on it, which checks every
  signature, and removes the folder however it ends. It then opens the panel,
  which an upgrade closes to replace it. It takes the arguments of
  `install.sh`, such as `--dry-run`, and makes no link.
- **`tfii-remove`**, which runs `uninstall.sh`, and **`tfii`**, which runs the
  installed command line.
- **The extension for Chrome and Edge.** `install.sh` copies it into
  `~/Library/Application Support/tfii/browser-extension`. A browser made from
  Chromium keeps the real path of an extension loaded unpacked, with links
  followed, so one loaded from Homebrew's folder would be lost at the next
  upgrade, which removes the old version's. Either uninstaller removes it.
- **The licences.** `THIRD_PARTY_LICENCES` holds the licence of every crate
  linked into the programs, written by `shared/rust/tfii-licence-notices` from
  what `cargo tree` resolves for macOS on Apple silicon. A few crates hold no
  licence text; `reviewed_texts.rs` there gives theirs, and a new one stops the
  package until someone has looked at it. Rust's own library's notices are the
  file its toolchain comes with.

The file `package-version` beside the scripts tells them they are in a package,
and only then do their words and steps differ from those for a source install.
Moving from one to the other needs nothing but running the other's installer.
With the same certificate the grants stay; `tfii-setup` says when they do not.

### At a release

1. Take out any added browser (`mise run browser:list`, then
   `browser:remove`). Set the version in `Cargo.toml` and the panel's
   `Info.plist`, commit, and tag the commit `vVERSION`.
2. `mise run build`, with the certificate every release is signed with.
   Another one costs everybody their Accessibility grants, so packaging refuses
   it: `homebrew/release-certificate.sha256` holds the certificate's SHA-256,
   which is public. Keep a copy of the signing keychain and its password off this
   Mac, since nothing can replace them. A project of your own made from this one
   puts its own certificate's there.
3. `mise run release:package`.
4. Publish the release `vVERSION` on GitHub with the archive attached under the
   name it has, and with the signed Firefox add-on, which the closing words send
   people there for: `mise run firefox:check` holds it against a fresh build, and
   `mise run firefox:publish` has a new version of it signed first.
5. Only then copy `Formula/tfii.rb` over the one in the tap,
   `TheScottBot/homebrew-tap`, and push it. A formula published first names a
   file that is not there.
6. Try it: `brew install thescottbot/tap/tfii`, then `tfii-setup`.

Never replace the archive of a published release: its digest is in the formula,
and Homebrew would refuse it.

## Installing

```sh
sh packaging/macos/install.sh --dry-run
sh packaging/macos/install.sh --link-command
```

`mise run refresh`, from `mise.toml` at the repository's root, builds the
release, runs the second of these and opens the panel again.

`--link-command` links `~/.local/bin/tfii` to the installed `tfii`, so the
command line runs by name with no administrator rights (T26);
`--no-link-command` does not, and giving both is a usage error. With
neither, the installer asks once, "Link tfii into ~/.local/bin so you can
run it by name? [y/N]", when standard input and output are both a terminal,
and otherwise does not link and says how to (run it again with
`--link-command`).

From the release folder (`--from` to name another), the installer:

1. checks every executable's, background bundle's and the panel's signature
   and identifier (a release whose daemon or provider is bare, from before
   the bundles, is refused), the resource bundle, that the panel's folder is `/Applications` or
   `~/Applications` (the default; `--applications-folder` chooses), that no
   other app stands where the panel goes, that each LaunchAgent's path
   can be written, and, when linking, that `~/.local/bin/tfii` is either
   absent or already a symbolic link to the installed `tfii` (a file, a
   folder, or a link to anything else there is refused, as is a
   `~/.local` or `~/.local/bin` that is not a folder), all before changing
   anything, so a refused install leaves a running install running;
2. copies the native host and the command line into
   `~/Library/Application Support/tfii/bin`, each beside its final name
   first and then moved into place. This comes before the daemon stops: a
   browser starts its host again as soon as the daemon goes, and a host
   whose file is replaced under it is refused by a daemon signed with a
   certificate (section 11), which would leave the browser's tabs out for up
   to a minute;
3. stops the LaunchAgents if they are running, and places the background
   bundles in the same way, then removes the bare `tfiid` and
   `tfii-provider-macos-windows` an install from before the bundles left;
   when linking, it creates `~/.local/bin` if it is missing and links
   `~/.local/bin/tfii` to the installed `tfii`, leaving a link already
   there as it is;
4. places `tfii.app` in the Applications folder, stopping a copy running
   from there first, and removes one an earlier install put in the other
   Applications folder;
5. writes `io.github.thescottbot.tfiid.plist` and
   `io.github.thescottbot.tfii-provider-macos-windows.plist` in
   `~/Library/LaunchAgents`: each runs the executable inside its bundle with
   no arguments, but for the window provider's `--ask-for-permission`, which
   has it ask macOS for its permission when it has none, at
   load and so at every login (`RunAtLoad`), kept running and restarted by
   launchd with its default throttling (`KeepAlive`, section 15, WD2), and
   sends standard error, where both write their structured lines, to
   `~/Library/Logs/tfii/EXECUTABLE.log`; each is checked with `plutil -lint`;
6. loads both with `launchctl bootstrap gui/UID`;
7. runs the installed `tfii-browser-native-host register`, which writes a
   native messaging manifest for each supported browser present, naming the
   installed host; the folders it creates are recorded even when it fails,
   so the uninstaller can remove them. Folders under
   `~/Library/Application Support/tfii` are never recorded this way: the
   daemon, already started, may make its socket folder meanwhile, and that
   folder is removed as the daemon's. A `folder` line for the socket folder,
   which installs before this rule wrote, is accepted by the uninstaller.

It records every folder it creates, and where it placed the panel, in
`~/Library/Application Support/tfii/install-receipt`. Running it again
replaces what it installed and leaves the same result. It prints the steps
that are the user's: opening the panel, granting the window provider
Accessibility, answering
the panel's question on its first launch about starting at login (Start at
login in its menu bar menu changes it later), running the command line, and
loading the browser extension. After linking it says whether `~/.local/bin`
is on PATH and, if not, gives the line to add to `~/.zprofile`; it never
edits a shell file. Neither the link nor `~/.local/bin` is recorded in the
receipt. A dry run says what it would do about the link. It never changes a
privacy setting; [docs/TROUBLESHOOTING.md](../../docs/TROUBLESHOOTING.md) explains
the grants.

## Uninstalling

```sh
sh packaging/macos/uninstall.sh --dry-run
sh packaging/macos/uninstall.sh
```

In reverse: stops and removes both LaunchAgents, runs the installed native
host's `unregister`, stops and removes the panel (refusing if the bundle in
its place has another identifier, and leaving a link there, and what it
points to, alone), removes `~/.local/bin/tfii` only when it is a symbolic
link to the installed `tfii` (anything else there is left and named, and
`~/.local/bin` itself is never removed), removes the executables and the background bundles (and
the bare copies of an install from before the bundles), the two logs and the socket and
lock the daemon leaves, then the receipt, and then each folder the receipt
names, innermost first and only when empty. A file of the user's own in
`~/Library/Application Support/tfii`, such as a theme, is kept, and the
folder named; the panel's settings are kept too. It prints what is left to
the user: removing the Accessibility entries with the minus button (WF14),
an entry left for the provider run bare by an earlier install among them,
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
(TESTING.md at the root), assembles a release from the debug executables and a
stand in panel, signed ad hoc, and installs into and uninstalls from a fresh
temporary home folder per test. launchctl is replaced by
`tests/fake-launchctl.sh`, which keeps the loaded labels in files, and a
tripwire takes its place on PATH, so nothing reaches launchd. The tests cover:
every identifier and signature; the resource bundle's place; the background
bundles' keys, icon and signatures; the panel's icon; the icon holding every
size the renderer draws; an icon file that is not an icns refused; the default
identity; each LaunchAgent's keys, its lint and its bootstrap into the user's
domain; the native messaging manifest written and removed; installing twice; an
install over the layout from before the bundles leaving what a fresh install
leaves, and an uninstall of that layout leaving the home folder as it was; a
release of that layout refused; an assembly of that layout replaced, and a
marked assembly whose bundle is a link refused; dry runs printing every action
and changing nothing; refusing a panel outside an Applications folder, a
missing release, a wrongly signed executable and a planted bad path, each with
nothing changed; the home folder exactly as it was after uninstalling,
including what a daemon leaves; the user's own files kept; uninstalling twice;
a failed `unregister` reported while everything else is still removed, and a
second run finishing; refusing to remove another app; that no script names a
tool that changes a privacy setting; and that the real launchctl was never run;
the native host replaced before the daemon is stopped; a daemon signed with
tfii's own certificate accepting only the program signed for a provider's id,
and any program as a consumer, and a native host signed with it refusing to
run for a shell; a browser added after a yes at a terminal, with a crafted name
or signature unable to change what is shown, and one that is unsigned, signed
ad hoc, altered, no browser or unable to find tfii refused; a list with
anything else in it stopping the build; a build asking about a list only when
the installed host, signed by the same certificate, does not hold it, and
stopping where there is no one to ask;
a home folder and the scripts reached through a linked folder, as macOS's own
temporary folders under `/var` are; and refusing to assemble into a folder that
is not an earlier assembly: a user's folder, an unmarked one shaped like an
assembly, or a marked one holding a file of another's; and the command line's
link: made with `--link-command`, not with `--no-link-command`, nor without a
terminal and either choice (the way to link said instead), asked about once at
a terminal (through script(1)) with no as the default, both choices a usage
error, a file, folder, broken link or link elsewhere at `~/.local/bin/tfii`, or
a `~/.local/bin` that is a file, refused before any change, an existing link to
the installed `tfii` kept, the PATH line given only when `~/.local/bin` is not
on PATH, the uninstaller removing its own link and keeping `~/.local/bin` and
anything else there, and dry runs of both changing nothing; and tfii's own
certificate, made by the real setup in a temporary home folder, whose keychains
are the only ones looked in: a release signed with it installs, and keeps the
same designated requirement after a rebuild; its keychain is locked while the
build compiles and after signing ends, fails or is stopped by any signal, also
when one comes again during the cleaning up; only `codesign` may use the key
and it cannot be exported; the password, typed at a terminal, is in no
program's arguments, nor in the compiler's environment, nor shown; a wrong one,
or no terminal, stops the build before it compiles; a named identity wins;
without the setup the same identity is looked for and the same `codesign`
command given (both stand ins); a second setup is refused, and one that fails
or is stopped leaves nothing. The suite ignores SIGPIPE, as git does for the
hook that runs it, and the stage stops each suite after 600 seconds
(`TFII_PACKAGING_TIME_LIMIT_SECONDS`), so a hang fails fast. The same stage
runs `tests/probe-packaging-t10.sh`, the edge cases found in testing: home
folder names holding spaces, quotes, parentheses and brackets; another app
where the panel goes refused before anything changes; tampered receipts; linked
Applications folders and panels; failed bootstraps, registrations and removals
each leaving a state a second uninstall cleans; and dry runs over an install.
The Homebrew package is tested in the same suite, with a copy of the repository
that has a commit and a tag of its own, a release signed with the tests'
certificate, and `tests/stand-in-homebrew.rb`, which does what the formula says:
each refusal above; the formula's version, address and digest; the installed
programs being the signed ones, byte for byte; a licence for every crate linked;
the closing words, and those of a source install unchanged; `tfii` before and
after `tfii-setup`; moving from a source install and back; and macOS or a
processor that is not enough refused. Homebrew itself is not run.
The stage `macos-release` builds the real release ad hoc in continuous
integration, and so also shows that no real program holds a builder's path.

## Decisions the specification does not settle

Taken for T10 and settled by the author on 16 December 2026:

- The app bundle's name stays `tfii.app`; its `CFBundleName`, set in
  `products/tfii-panel/AppBundle/Info.plist`, is `The fuck is it?`. System
  Settings lists the panel by its file name, `tfii`, beside
  `tfii-provider-macos-windows` (checked by the author on 14 December 2026).
- The executables' folder stays `~/Library/Application Support/tfii/bin`, as
  The Front Buttons installs its own, needing no administrator rights. The
  background bundles go in the same folder (T10b), beside the two bare
  executables, so one folder holds everything the installer runs. The
  command line client is reached through an optional link,
  `~/.local/bin/tfii`, which the installer offers and the uninstaller
  removes (T26).
- The panel's login start stays the panel's own Start at login, which the
  panel offers once, on its first launch (T27); recorded as deviation DM1 in
  [IMPLEMENTATION_DEVIATIONS.md](IMPLEMENTATION_DEVIATIONS.md).
- The user's own files in `~/Library/Application Support/tfii` are kept by
  the uninstaller, and so are the panel's settings, in
  `~/Library/Preferences/io.github.thescottbot.tfii-panel.plist`; the
  uninstaller names both.
