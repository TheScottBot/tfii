# browser-bridge

The browser bridge (section 10, WE8): a WebExtension for Chromium browsers
and Firefox, in TypeScript, and a native messaging host in Rust. The
extension mirrors each browser's windows and tabs, leaving out private
windows and excluded hosts as its own options and the configuration file say,
and focuses a tab when asked; the host, which the browser starts
when the extension connects, relays between the extension and the daemon as
the provider `browser-bridge`. It is the only source of browser tabs, on
both platforms (WD22).

- `extension/`: the extension, with `tabs`, `nativeMessaging` and `storage`
  permissions only, and every protocol type generated from `shared/protocol`.
  `pages/` holds its options page.
- `native-host/`: the host, `tfii-browser-native-host`.
- `bridge-values.json`: the values both share, such as the extension ids and
  the host's name, written once.

## Building

The extension, from the repository root after `pnpm install`:

```sh
sh .githooks/checks.sh typescript
```

which compiles, lints, tests and writes `extension/build/firefox` and
`extension/build/chromium`, each ready to load. The host, from inside
`native-host`:

```sh
cargo build --locked --release
```

## Installing

`packaging/macos/install.sh` installs the host and runs
`tfii-browser-native-host register`, which writes a manifest for each
supported browser present on the machine, naming the installed host;
`uninstall.sh` runs `unregister`. The extension is installed by hand
(WD14): in a Chromium browser, load `extension/build/chromium` as an
unpacked extension; regular Firefox keeps only a signed extension (WF4), so
it needs a signed build of `extension/build/firefox`, and Firefox 140 or
later, which asks at install for consent to the browsing activity the
extension declares (PRIVACY.md). After
signing, `sh extension/scripts/check-signed-addon.sh <file.xpi>` checks the
signed add-on holds this checkout's build and nothing else, and prints its
SHA-256; the changelog records it with the commit. [Signing for Firefox](#signing-for-firefox) does all of this.
Update the native host and
the daemon together, before extension 0.3.0: a host from before it refuses the first
snapshot that carries tab positions.

## Signing for Firefox

With mise, from anywhere in the repository on macOS:

| Command | What it does |
|---|---|
| `mise run firefox:publish` | checks and builds the extension, asks, sends the build to Mozilla to be signed, unlisted, and checks that what comes back is that build |
| `mise run firefox:install` | opens the signed add-on in Firefox, which asks before installing it |
| `mise run firefox:check` | checks the signed add-on again, against a fresh build |
| `mise run firefox:build` | checks and builds the extension only |

Mozilla signs each version once, so raise `extension_version` in
`bridge-values.json` first, and commit: a build is sent only from a tree with
nothing left to commit, and the commit is printed for the changelog. A signed
add-on is kept in `extension/signed`, which git ignores.

The first command asks for the two keys Mozilla gives at
<https://addons.mozilla.org/developers/addon/api/key/>, without showing them,
unless `WEB_EXT_API_KEY` and `WEB_EXT_API_SECRET` hold them. They are kept
nowhere. Nothing but Node and this repository's own code is given them:
`extension/tools/addon-signing.ts` speaks to Mozilla's
[add-on API](https://mozilla.github.io/addons-server/topics/api/addons.html),
sends the keys' tokens to `addons.mozilla.org` alone, and uses no package.

If it is stopped, or Mozilla takes long, run it again: a version Mozilla
already has is downloaded and checked, not sent again.

A copy of this project published by someone else needs identities of its own:
Mozilla signs `firefox_extension_id`, in `bridge-values.json`, for its owner
only.

## The daemon

The browser starts the host when the extension connects, whether or not the
daemon is there. The host sends the extension its settings at once, then
waits for the daemon as a provider does
([TRANSPORT.md](../../shared/protocol/TRANSPORT.md), section 3). On macOS it
watches the socket's directory and connects when the daemon is listening,
with a look every 5 seconds behind that; on Windows, which does not say when
a pipe is made, it tries again after pauses that grow from 50 milliseconds to
a second.

While it waits it goes on reading the extension. A port the browser closes
ends it at once. The extension's hello is checked as it always is and held
for the daemon. The most the host holds is one native message of the largest
size, 1 MiB; an extension that sends more before the daemon is there, which
ours never does, ends the host with the category `too_much_before_daemon`.
The host has no limit of its own on the wait. Its 10 seconds for the
daemon's welcome count from when the daemon was connected.

A wait is a normal start and is not logged. A host whose port closes while it
waits ends with the category `extension_closed_before_daemon`. A daemon that
cannot be reached for a reason waiting does not mend, such as a socket this
user may not open, is logged as `native_host_daemon_unreachable` and ends the
host.

One limit stays. The extension closes the port when no welcome has come
within 10 seconds, and tries again after 1 second, then 2, 4 and so on up to
60. A daemon that starts while a port is open is met at once; one that
starts between two ports is met when the extension next tries, so after a
long absence up to 60 seconds later. Only a change to the extension could
mend that. However long the daemon was away, the first welcome is answered with
every tab.

## Configuration

The bridge has two settings, the hosts never reported and whether private
windows are, and each is set in two places. What either place leaves out is
left out. How much of each tab is shared is a third, set in the extension's
options alone ([How much is shared](#how-much-is-shared)).

**The extension's own options** are kept by the extension in its browser's
storage (T71). Open them from the extension's entry in the browser's list of
extensions. Hosts are written one on each
line, and a line that is not a host name is refused by its number. Until they
are first saved, no host is left out by them and private windows are. Each
browser, and each profile, has its own.

**The configuration file** can only leave out more. Its hosts are added to
the extension's, and the options page lists them, with a button that copies
them into the extension's own list, so that they stay left out if the file is
changed. Private windows are reported only when the extension's option and
the file's `index_private_windows` are both on, and the browser lets the
extension run in private windows. Someone who had them on in the file before
extension 0.4.0 must now turn them on in the options too.

If the extension's own settings cannot be read, it reports no window or tab,
and shows itself degraded with the reason, which names a host by its position
and never by its text. Saving them again on the options page mends it.

The file is that of section 15, `configuration.json` in the `tfii` folder
(`shared/configuration/README.md`):

```json
{
  "format_version": 1,
  "browser": {
    "index_private_windows": false,
    "excluded_url_hosts": ["bank.example"]
  }
}
```

Private windows are left out unless `index_private_windows` is `true` and the
extension's own option is on, and a tab whose host is a rule, or a subdomain of one, is never reported. The
native host reads the file as it starts, and again whenever it may have
changed, and applies it when its bytes differ from the last read. On macOS
it is told of a change to the file, to its folder, or, where the file is a
symbolic link, to what the link leads to. It looks a tenth of a second after
the first change it is told of, which gives most programs time to finish
writing, and at most once a second while changes go on. A program that pauses
for longer part way can have its file read half written: the file is then
refused, the last good rules stay, and the next look mends it. A look every 30
seconds finds a change that was never told (`shared/configuration/README.md`
names them). On Windows it looks once a second. A file found gone is taken as
gone only when it is still gone a second later. The host sends the settings
to the extension in a message of its own on the native port:

```json
{"jsonrpc": "2.0", "method": "bridge.settings", "params": {
  "version": {"major": 1, "minor": 0},
  "index_private_windows": false,
  "excluded_url_hosts": ["bank.example"]}}
```

The method and version are in `bridge-values.json`. The extension refuses a
major version it does not read. While the file is refused, the message also
holds `configuration_problem`, the reason, which names a rule by its
position and never by its text; the settings beside it are the last good
ones, from this host or from `configuration.last-good.json`, and are left
out when there are none. A rule the format accepts but the browser cannot
read as a host matches nothing, and every other rule still applies. The
bridge reports itself degraded naming that rule's position, and that of any
rule read as a host no site is likely to have, which still matches that host.

The extension reports nothing in a session until that session's settings
arrive and its own are read, so an excluded tab or a private window is never sent before the rules.
A host that sends none within 2 seconds, one from before the file existed,
leaves the last settings the extension has had, the defaults if none, beside
its own. A refused
file, or settings the extension cannot read, before it has ever had good ones
leaves it reporting no window or tab until good ones come. A change of settings
re-judges every window and tab at once: newly excluded tabs are removed and
newly allowed ones added. A refused file leaves the last good settings in
force: the extension never replaces the rules it holds because a message
carries `configuration_problem`, so a new host whose file is broken keeps the
rules an earlier one sent, and the bridge reports itself degraded, reason
`other`, with the reason as the detail, so `tfii providers` shows it; the host
logs it once per change of the file, as `native_host_configuration_refused`
with its category, field and a rule's position.

## How much is shared

The extension's options hold a choice of how much of each tab it sends (T76).
It never changes which tabs are left out: hosts and private windows are judged
first, on the whole address.

| Choice | Sent for a page titled "Plan" at `https://example.org/team/plan?draft=2` | What search loses |
|---|---|---|
| Everything, the default | "Plan" and `https://example.org/team/plan` | nothing |
| Site only | "Plan" and `https://example.org/` | words found only in the address's path, such as `team` |
| Titles only | "Plan" | the site as well, such as `example.org` |

With Site only, a source or reader view is sent as the site of the page it
shows, and an address with no site, such as `about:config`, is not sent, though
its tab is. The daemon needs no address: files and settings pages have always
come without one. Alias rules that match an address, which the daemon has but
no file sets yet, would match less in the same way.

A title that is really an address is cut too. With Site only it loses its path;
with Titles only the tab is listed as "New tab". With either, so is a tab
titled with a file's path or an `about:` address. A name, alone or with words
after it, that the tab's address does not hold as its host, such as `Node.js`
or `report.pdf`, is taken for the page's own title and kept, once the page has
loaded. So with Titles only a page titled with its own host, such as
`example.org`, is "New tab". A title in an extension's own viewer that starts
with a host of one word, such as `intranet/plan`, is not known for an address
and is sent.

A page's own title that starts as an address does, such as `https://example.org
is down`, is held back in the same way. Titles a browser makes up from more
than an address, such as `Index of /plans/`, are sent, and so is one left from
an earlier page when the bridge starts while its tab is loading, until the
page gives its own.

A change of the choice sends every tab it affects again at once. The daemon
keeps nothing of what a tab was before; another program that was already
reading the list may.

The choice is kept with the extension's other settings, as `sharing`, and only
when it is not Everything. Extension 0.4.0 does not know that name: put back
over a choice of less, it reports nothing but that its settings cannot be read,
until they are saved again on its options page. Settings with no such name, as
0.4.0 stored them, mean Everything. A choice that cannot be read is refused
with the rest of the settings, and the options page then asks for it anew
before it saves. The choice is not in `configuration.json`, and nothing the
file or the native host says changes it.

## Addresses

With everything shared, a tab's address is sent without its `?` or `#` and
anything after them,
whatever the form it comes in: `view-source:` keeps its prefix, a reader view
is sent as the address of the page it shows, and an address that cannot be
cut safely is not sent, though the tab is. Exclusion is judged first, on the
whole address. So a tab cannot be found by text after the `?` or `#`, such as
a video's id or a search, unless its title holds it too.

## Where it came from

Written for WE8, with Firefox's presence on macOS corrected by T8a. The Plan
stage record is `docs/evaluation/ACTUAL_CONTRACT_EVALUATION.md`; departures
are in `IMPLEMENTATION_DEVIATIONS.md`.
