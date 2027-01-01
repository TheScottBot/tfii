# Troubleshooting on macOS

tfii needs one permission, Accessibility, for one of its parts, the window
provider, and nothing else (WR15). Before macOS 27.3 the panel needs it too, for
its double tap. Neither the installer nor anything else in
tfii changes a privacy setting: granting and removing are always yours, in
System Settings.

## Granting Accessibility

| Entry in System Settings | What it is | Why it needs Accessibility |
|---|---|---|
| `tfii-provider-macos-windows` | the window provider, `tfii-provider-macos-windows.app` in `~/Library/Application Support/tfii/bin` | to read window titles and raise windows |

After installing:

1. Open `tfii.app`, the panel, from the Applications folder the installer
   named. From macOS 27.3 it needs no permission. Before macOS 27.3, allow it
   Accessibility too: see The panel and its double tap, below.
2. The panel explains the permission in a window that opens by itself once, and
   its button opens the right page of System Settings. While the permission is
   missing, for every app or for some, "Choose what tfii can see…" in the panel's
   menu bar menu opens the window again. The window closes by itself once every
   app is allowed.
3. The window provider is already running under its LaunchAgent, and asks
   macOS each time it starts with no permission. Before macOS 27.3 that shows a
   dialog, and in System Settings, Privacy and Security, Accessibility, you
   switch `tfii-provider-macos-windows` on. On macOS 27.3 and later there may
   be no dialog; see
   [Allowing the window provider](#allowing-the-window-provider-on-macos-273-and-later).
4. The provider checks again at its next resync, within 15 seconds. The panel
   reads that within another 30, and then its menu bar icon is no longer muted
   and its menu no longer reports the window provider as degraded with
   `permission_missing`.

The daemon, `tfiid`, never needs a permission and should never be in the
list: it reads and focuses nothing itself. If it appears, remove it.

### The panel and its double tap

To see the double tap of the summon key, the panel watches the modifier keys,
such as Command, and how many keys have been pressed, never which. Whether that
needs a permission depends on your version of macOS, which About This Mac shows.

- **macOS 27.3 and later:** no permission is needed. If the panel is in the
  Accessibility list, from an earlier version of tfii or of macOS, you can
  remove it: in System Settings, Privacy and Security, Accessibility, select
  `The fuck is it?` (or `tfii`) and press the minus button. Keep
  `tfii-provider-macos-windows`.
- **Before macOS 27.3:** the panel must be allowed Accessibility, or the double
  tap does nothing. While it is not, the panel and its menu bar icon say
  "Accessibility is not granted". In the same list, switch on `The fuck is it?`
  (or `tfii`); if it is not there, press the plus button and choose `tfii.app`
  from its Applications folder. The message goes by itself, within 30 seconds.

On either, a key chord such as Option and Space, the menu bar icon's menu and
the link `tfii://summon` open the panel with no permission.

### Allowing the window provider on macOS 27.3 and later

macOS 27.3 calls the permission System & App Protection Override, in System
Settings, Privacy and Security.

1. Open that page, with the button in the panel's window or by hand, and press
   the plus button. `tfii-provider-macos-windows` is
   in its menu, under Recently Requested, because the provider has asked.
   Choose it.
2. If it is not there, choose the file instead: press Command, Shift and G,
   paste `~/Library/Application Support/tfii/bin`, and choose
   `tfii-provider-macos-windows.app`.
3. macOS shows several red warnings before it lets a program control every
   app. They are the same for any program that asks for this, and say how much
   it allows, not that something is wrong with tfii. tfii uses it to read the
   titles of windows and to bring a window to the front, and for nothing else
   ([PRIVACY.md](../PRIVACY.md)).
4. Allow everything, or press Choose Apps to allow only some.

**With Choose Apps,** tfii lists every window of the apps you choose. Any other
app that is open is listed once, by its name, and choosing it brings the app to
the front, not one of its windows. `tfii providers` and the menu bar icon then
report the window provider as degraded, with the number of apps it cannot see:
"tfii works, but macOS does not let it see the windows of 3 applications".
Nothing is broken, and if that is what you want, there is nothing to do. The rare
app with no bundle identifier is in that number but is not listed.

**"Until tomorrow".** An app you choose is allowed only until the next day at
first. After that tfii lists it by its name again. To keep it, open the
provider's entry on the same page and set the app to At Any Time.

**An app that is not offered.** macOS may leave some apps, Finder among them,
out of Choose Apps. tfii then lists that app by its name. Only allowing
everything shows its windows.

A change is noticed within 15 seconds, with nothing to restart. With no app
allowed at all, tfii lists no windows.

What macOS shows and does here was seen on macOS 27.3.1 with a small test
program. The window provider itself has not yet been tried there with chosen
apps.

### After upgrading from an install that ran the provider bare

Installs made before the background bundles ran the window provider as a
bare executable, `~/Library/Application Support/tfii/bin/tfii-provider-macos-windows`.
It now runs from its own app bundle, `tfii-provider-macos-windows.app` in
the same folder, so that System Settings shows it, and the daemon, with the
interrobang icon. macOS keeps a grant for a bare executable against its path,
and the bundle has another path, so the old grant does not carry over:
grant it once more, as in step 3 above, and remove the old entry, which
still names the bare path, with the minus button. The installer removes the
bare files and says so. This is needed once, not after every upgrade.

## What macOS 27 shows about the grant

From macOS 27, System Settings calls Accessibility "Control your entire Mac
and all apps" and marks every app that has it with a red exclamation mark.
That includes the window provider, along with any other app granted it. The
mark warns that the permission is wide; it is not an error.
Removing the provider's access stops tfii finding or raising windows, as
above.

macOS 27 also lists in the menu bar, all the time, each app that is using
Accessibility. `tfii-provider-macos-windows` appears there as accessing
several apps, for example "Accessing Discord and 11 more". That is
expected: the provider watches every app that has windows so that the
panel's list is already current when it opens. Watching only while the
panel is open would make it slower to open and could miss changes, so the
entry stays. The Live Activity switch in the provider's entry in System
Settings only decides whether macOS also shows a Live Activity; switching
it off is harmless, and the menu bar entry stays either way.

## A grant that is switched on but refused

macOS records each grant against the code signature it saw first. The window
provider is listed by its bundle's name, and after it is replaced by a build
signed differently (for example, an ad hoc build replaced
by one signed with a certificate, the other way round, or one certificate
replaced by another), System Settings
still shows the old entry switched on while macOS refuses it: `tfii providers`
and the menu bar icon report the window provider degraded although the
switch is on (WF14).

To fix it:

1. In System Settings, Privacy and Security, Accessibility, select the entry
   and remove it with the minus button. Switching it off and on again is not
   enough.
2. Add it again: for the window provider, press the plus button and choose
   `tfii-provider-macos-windows` under Recently Requested, or press Command,
   Shift and G, paste `~/Library/Application Support/tfii/bin`, and choose
   `tfii-provider-macos-windows.app`; then switch it on. The panel needs an
   entry only before macOS 27.3: do the same with `tfii.app`.
3. The provider sees the grant at its next resync, within 15 seconds. To
   have it checked at once, without logging out, restart it:
   `launchctl kickstart -k gui/$(id -u)/io.github.thescottbot.tfii-provider-macos-windows`.

A release signed with a certificate, tfii's own or the one WD12 names, keeps
its grants across rebuilds, because the grant follows the identifier and the
certificate. An ad hoc build does not: every rebuild needs this again. The
installer says when the release it installs is signed ad hoc;
`mise run signing:setup` makes a certificate to sign with instead
([packaging/macos/README.md](../packaging/macos/README.md)).

### After changing the certificate

The first install after `mise run signing:setup`, on a Mac where tfii was
already installed, is signed differently from the last one, so its grants are
refused as above. Follow the three steps once, for the window provider. If the
panel has an entry too, remove it, and add it again only before macOS 27.3. Remove
each old entry rather than only adding a new one: an entry left there still
lets a program signed the old way have the permission.
The same goes for changing between tfii built from source and tfii from
Homebrew, which are signed differently unless you hold the certificate of both;
`tfii-setup` says so when it happens. Later builds keep the new grants. Nothing else needs doing: the daemon, the
command line and the browsers' native host hold no permission.

### A build asks for a password, or says it cannot

Once `mise run signing:setup` has been run, each build asks for the password
chosen then. It is not your login password. If it is refused, nothing has
been compiled or changed: run the build again. If it is forgotten, it cannot
be recovered; remove the keychain and run the setup again, as
[packaging/macos/README.md](../packaging/macos/README.md) says, then grant
Accessibility once more. If the build says there is no terminal to ask in,
run it by itself in a terminal.

## What to check

- **Is everything running?** `tfii providers` lists the window provider and
  its status. The command line is
  `~/Library/Application Support/tfii/bin/tfii`; it runs by name as `tfii`
  when the installer linked it into `~/.local/bin` (`--link-command`) and
  `~/.local/bin` is on PATH. If the shell says `command not found`, run
  `ls -l ~/.local/bin/tfii` to see the link, and add
  `export PATH="$HOME/.local/bin:$PATH"` to `~/.zprofile`; the installer
  never edits a shell file. If it says the daemon is unavailable, the daemon's LaunchAgent
  is not running: check `launchctl print gui/$(id -u)/io.github.thescottbot.tfiid`.
  The window provider's label is `io.github.thescottbot.tfii-provider-macos-windows`.
- **Background items.** When the installer loads the LaunchAgents, macOS may
  notify you that background items were added. System Settings, General,
  Login Items and Extensions, under Allow in the Background, lists them as
  `tfiid` and `tfii-provider-macos-windows`, with the generic icon of an
  executable, as Login Items shows an icon only for an item that belongs to
  an app. If either is switched off there, it does not run; switch it on. An entry with the generic icon of an executable is one macOS kept from
  an install that ran them bare; the executable it names is gone, so it
  runs nothing. Whether macOS removes such an entry by itself, and when, is
  not yet confirmed.
- **The logs.** `~/Library/Logs/tfii/tfiid.log` and
  `~/Library/Logs/tfii/tfii-provider-macos-windows.log` hold one JSON object
  per line, with event names and reason categories but never a title, URL,
  path or query. A provider that reports `degraded` with an accessibility
  reason needs its grant checked as above. The logs are not rotated.
- **A browser's tabs, or every window, are missing.** Where tfii is signed with
  a certificate, the daemon takes them only from its own programs. Its log then
  has a `refused` line: `provider_program_unrecognised` means the daemon and
  that program are from different builds or signed with different certificates,
  and installing one release again mends it; `provider_program_replaced` means
  the program's file was replaced while it ran, and restarting the browser
  mends it at once. The native host writes to the browser's own log. There
  `browser_not_recognised` means the browser is not Edge, Chrome or Firefox as
  their vendors sign them, nor one added when tfii was built.
- **Another browser.** A tfii signed with a certificate works with Edge, Chrome
  and Firefox, and with the browsers added before it was built. To add one, run
  `mise run browser:add` in the repository and drag the browser in, then
  `mise run refresh`. It says so when a browser cannot be added: one whose maker
  does not sign it with an Apple Developer ID, as some makers of Firefox forks
  do not, or one that looks for helpers in a folder where tfii does not put any,
  as most browsers made from Chromium do, though not Brave. If one made from
  Firefox was added and still shows no tabs, it probably has a folder of its
  own too. **If you installed tfii with Homebrew, no browser can be added:** the
  browsers are part of the signed programs, and those of the package work with
  Edge, Chrome and Firefox only. For another, build tfii yourself, as the
  README of <https://github.com/punkdev-fyi/tfii> says.
- **Installed with Homebrew.** `brew install` and `brew upgrade` only bring the
  package; `tfii-setup` installs it, so run it after each. If `tfii` says it is
  not set up, that is what is missing. If the extension in Chrome or Edge is
  older than tfii after an upgrade, press Reload on the browser's extensions
  page. If `tfii-setup` says the package is damaged, run `brew reinstall tfii`.
- **A daemon or provider that cannot start.** launchd starts each again
  after it ends, at most once every 10 seconds (its default throttling, WD2),
  so one that fails at every start writes a line to its log each time, about
  8,640 a day. If a log grows quickly, read its last lines for the reason
  (`tail ~/Library/Logs/tfii/tfiid.log`), fix it, and restart the agent with
  `launchctl kickstart -k gui/$(id -u)/io.github.thescottbot.tfiid`; to stop
  it until the next login meanwhile, use
  `launchctl bootout gui/$(id -u)/io.github.thescottbot.tfiid`. Deleting the
  log while the agent is stopped is safe.
- **The panel is in an Applications folder.** macOS cannot list an app
  outside `/Applications` or `~/Applications` for the Accessibility grant,
  which the panel needs before macOS 27.3, and shows nothing at all in that
  case (WF15). The installer refuses any other folder.
- **The panel starts at login.** Choose Start at login from its menu bar
  icon. If macOS asks for approval, give it in System Settings, General,
  Login Items.
- **Secure Keyboard Entry.** While a terminal's Secure Keyboard Entry is on,
  the double tap still works, but the panel may not notice a letter typed
  between the two taps.

## Removing tfii

If you ran `brew uninstall tfii` before `tfii-remove`, tfii is still installed
and running, and the command that removes it is gone. Install the package again
with `brew install thescottbot/tap/tfii`, run `tfii-remove`, then
`brew uninstall tfii`.

`packaging/macos/uninstall.sh`, or `tfii-remove` if you installed tfii with
Homebrew, removes everything the installer placed, but
it cannot remove the grants: macOS offers no way to remove a grant other
than the minus button (WF14), and tfii changes no privacy setting.
Afterwards, in System Settings, Privacy and Security, Accessibility, remove
`tfii-provider-macos-windows` with the minus button, the panel's entry (`The
fuck is it?`, or `tfii`) if there is one, and any entry left from
an earlier install that ran the provider bare from
`~/Library/Application Support/tfii/bin`. If the panel was set to
start at login, remove it from General, Login Items too.

The uninstaller keeps the panel's settings, in
`~/Library/Preferences/io.github.thescottbot.tfii-panel.plist`, and your own
files in `~/Library/Application Support/tfii`; delete them yourself if you
no longer want them.

If the uninstaller reports a step that failed, such as unregistering the
browser manifests from a folder it cannot write, it still removes everything
else and exits with a failure. Fix the cause it names and run it again to
finish.
