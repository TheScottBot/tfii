# Security

The threat model for tfii as a whole, from section 22 of the specification.
Each product's SECURITY.md adds only its own boundary and refers here for the
rest.

## In short

tfii keeps other users of the computer, web pages and the network out. It does
not protect what it lists from other programs you run: your own account is the
boundary, on macOS and on Windows. If a program you run is hostile, it can read
the titles and addresses tfii lists, add false entries, and replace tfii's own
files. If that is not acceptable on a computer, do not run tfii there, or keep
sites out of it, or share only sites or titles, in the browser extension's
options (products/browser-bridge/README.md). The configuration file can keep
out more sites, but not let back in one the extension leaves out.

| Who | Reads the list | Adds false entries | Changes tfii itself |
|---|---|---|---|
| Someone on the network, or a web page | No | No, but a page chooses its own title | No |
| Another user of the computer, not an administrator | No | No | No |
| A program running as you | **Yes** | **Yes** | **Yes** |
| An administrator | **Yes** | **Yes** | **Yes** |

## What tfii holds

The registry holds sensitive metadata: window titles, document names, tab
titles and URLs, without anything after a URL's `?` or `#`, which the browser
extension never sends. It is held in the daemon's memory only, never written to
disk and never logged. Thing contents are never collected.

## Trust boundaries

- Every connection to the daemon's socket. The socket is in the user's own
  folder, its folder has mode 0700 and the socket mode 0600, and the daemon
  checks every peer's user id against its own and refuses any other; its
  clients refuse a daemon that is another user's
  (shared/protocol/TRANSPORT.md).
- Every value a provider supplies. Providers are untrusted with respect to
  the registry: they run as the same user but could be any program that user
  runs. Every message is bounded by the schema, unknown fields and methods
  are refused, and a provider id is accepted only if it is enabled and, on
  macOS where tfii is signed with a certificate, only from the program tfii
  signs for it.
- The browser extension's messages to the native host, which accepts only
  the extension ids it was built with and, on macOS where it is signed with a
  certificate, runs only for Edge, Chrome or Firefox as their vendors sign
  them, or a browser whoever built tfii added.
- The configuration file. It can add to what the browser extension leaves out
  and never take from it.
- On macOS, the `tfii://summon` link, which any web page or application can
  open. It carries nothing: no search text, no Thing id and no action; any
  other form is refused and counted without its text.

## What tfii never does

- It opens no network listener and sends nothing off the machine (WR3). A
  test runs the daemon and checks with `lsof` that it holds no Internet
  socket (products/tfiid/TESTING.md).
- It runs, opens or launches nothing (WR1). The protocol has no operation
  that does, so it cannot become a general purpose remote control. There is one
  exception, on macOS: the button Open System Settings, in the panel's window
  about the permission, opens the page with that permission. The address is fixed
  in the panel, only pressing the button opens it, and it changes no setting.
- It asks for no permission but Accessibility on macOS (WR15), for the window
  provider alone, under its own signing identifier, and never for the daemon.
  The panel needs none from macOS 27.3; before it, its double tap needs
  Accessibility too, which the panel then holds under its own identifier. After
  updating to macOS 27.3 you can remove the panel's entry. On
  Windows it asks for none, and never for administrator rights.
- From macOS 27.3 the window provider works with chosen applications only: it
  reads those, and knows any other by its name. Its LaunchAgent has it ask
  macOS for the permission when it has none, which grants nothing by itself.
- Its installer and uninstaller never change a privacy setting.
- On macOS its executables are signed with the hardened runtime and no
  entitlements, and the installer refuses any that is not.

## The signing key, for those who build tfii

Whoever can sign with the key tfii is signed with can make a program macOS gives
tfii's Accessibility grants to. `packaging/macos/setup-signing.sh` keeps a key
for tfii alone in a keychain with its own password, unlocked only while a build
signs. A program already running as you could still use it in those moments, or
read the password as you type it. After changing certificate, remove the old
Accessibility entries, which still cover what the old one signed.

## Installing from Homebrew

This comes with the next release. Installing the package trusts these:

- **The tap.** A formula is a program that runs as you when Homebrew installs
  it. Homebrew loads one that is not its own only once you trust it, which
  naming it in full, `thescottbot/tap/tfii`, asks for and does for that formula
  alone. Whoever can change the tap decides what the next upgrade brings.
- **The download.** Homebrew checks the archive against the SHA-256 in the
  formula, so a changed download is refused. That shows it is the file the
  formula means, and nothing about what the file does.
- **The author.** The programs are signed with the author's own certificate.
  Apple has not issued it, and has not looked at the programs: they are not
  notarised, and macOS does not ask about them, since Homebrew does not mark
  what a formula downloads as coming from the Internet. `tfii-setup` checks that
  every program is whole and signed under its own name, but not by whom.
- **Whoever holds the key.** Another program signed with it would be given
  tfii's Accessibility grants. If you would rather trust nobody else's key,
  build tfii yourself, with a certificate of your own.

The package holds no added browsers, and the script that makes it refuses a
release that has any.

## Accepted risks

Recorded in the author's words, from section 22 of the specification, while
what to do about it (WD6) is weighed:

> any process running as the same user can read everything tfii lists, and ask it to bring a window or tab to the front, by connecting to the daemon or by running the command line. On macOS that can give it window titles it would otherwise need a permission to read, and on both platforms browser tab titles and addresses. tfii does not stop this today.

## Limitations

- On Windows, and on macOS where tfii is signed ad hoc or not at all, a
  process running as the same user can also connect as a provider under an
  enabled provider id that is not owned, such as the browser bridge's, and
  publish Things. It can also stand in for a real window: a Thing that names
  the same window number or frame, and holds more Things, is shown in the
  window's place, and choosing it tells that process so. The owned window
  provider's id admits one session at a time (section 15), but goes to
  whichever process asks first. The daemon's start line says
  `any_of_the_user` where this is so.
- On macOS, where tfii is signed with a certificate, the daemon accepts a
  provider only from tfii's own signed program, and the native host runs only
  for a real browser. That stops a program that merely says it is the browser
  or the window provider. It does not stop one that:
  - starts the real browser with a profile it controls, or changes the
    profile or the extension in use;
  - changes the browser's manifest so that the browser starts it, and then
    becomes the genuine native host with its own input in place of the
    browser's;
  - connects and becomes one of tfii's own programs before the daemon looks
    (shared/protocol/TRANSPORT.md, section 2);
  - reads the list, which any program of yours still can.
- A native host signed with a certificate refuses to run for any other browser,
  unless it was added before tfii was built. The added ones are part of the
  signed program; no file, setting or variable adds one to it later.
  `mise run browser:add` takes only an app signed with an Apple Developer ID
  that opens web pages and is not signed to let other programs' code in, shows
  who signed it, and asks. The build asks again whenever the list is not the
  installed tfii's, and always shows it. That does not stop:
  - a person who says yes without reading, or a maker who is not honest: an app
    can look like a browser and be signed by anyone with a Developer ID;
  - a program able to sign with the builder's certificate, or to change this
    repository's own scripts and sources before a build, or to answer in the
    builder's terminal;
  - a program that puts another host, or an earlier one of yours, in the
    installed one's place as the build looks: the build may then not ask, but
    still shows the list;
  - an earlier build that still holds a browser since taken out. The daemon
    takes it for its own, as the same certificate signed it, so a copy kept on
    disk can still be used: delete it.
- A process of the user can stop the daemon and listen in its place, and can
  replace tfii's programs and LaunchAgents, which are in the user's own
  folders. The programs then send what they find to the impostor.
- Checking the code signature of consumers as well would not keep the list
  from other programs: any process can run the genuine command line and read
  its output.
- On Windows tfii's programs are not signed (WD20), so nothing shows whether
  a copy is genuine. Windows lets any program of the user read other windows'
  titles without tfii.
- On macOS, connecting as a consumer gives such a process more than it may
  have by itself: other applications' window titles, which macOS otherwise
  gives only with a permission, browser tabs' titles and URLs, and the means
  to have a window that is open brought to the front. It gives no contents,
  no keystrokes and nothing that is not listed.
- What the browser extension leaves out is kept in the browser's own storage.
  That limits what there is to read; it does not stop a program of the user
  from reading what is sent. On Windows such a program may be able to alter
  that storage. Whether macOS's protection of other applications' files
  covers it was not tested.
- The signing certificate is self signed (WD12), so the signatures prove a
  build came from whoever holds that certificate's key, not who that is.
- On macOS every executable is signed with the hardened runtime, so another
  program cannot load its code into the holders of the Accessibility grant.
  macOS enforces that only while System Integrity Protection is on, as it is
  unless someone has turned it off.
  A build from before 29 December 2026 was not, and is signed by the same
  certificate, so an old copy kept on disk can still be used that way:
  delete it.
- The daemon's and window provider's logs, in `~/Library/Logs/tfii`, grow
  without rotation. They hold event names, counts and reason categories,
  never titles, URLs, paths or queries (section 21). A daemon or provider
  that fails at every start is started again by launchd at most every 10
  seconds, a line each time; `docs/TROUBLESHOOTING.md` says how to stop it.
- The install receipt, `~/Library/Application Support/tfii/install-receipt`,
  is a plain file the user can change. The uninstaller acts only on the
  lines the installer could have written: the two places the panel goes, and
  the installer's own folders and the browsers' manifest folders, written
  without `.` or `..` and, for folders, reached through no symbolic link
  below the home folder; anything else is ignored and reported, so a changed receipt cannot direct a removal
  elsewhere.

## Reporting a vulnerability

Report it privately at
<https://github.com/punkdev-fyi/tfii/security/advisories/new>, or with
"Report a vulnerability" on the repository's Security tab. Please do not open
a public issue for it.
