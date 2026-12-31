# Privacy

What tfii collects and what it does not, for the whole of it. Each product's
PRIVACY.md says what that product itself handles.

## What is indexed

Only metadata needed to find and focus what is already open:

- windows: their titles and the application each belongs to, from the macOS
  Accessibility interface. A browser's window is listed under the browser's
  name alone, such as "Firefox window", since its title is the page in
  front, and an application macOS does not let tfii read is listed by its
  name;
- browser tabs and windows: titles and URLs, from the browser extension. A
  URL is sent without anything from its first `?` or `#` on, which on some
  sites names what was searched for or carries a sign in token, and without a
  user name or password. Its path is sent, with any token a site puts there,
  and a title a page writes itself is sent as it is, so may still name what was
  searched for. Web addresses (`http`, `https`, `ws`, `wss` and `ftp`), Firefox's own `about:` pages, and the source or reader view of
  a web page are sent with their URL; a file or any other page by its title
  alone;
- for each, the identifiers needed to focus it again.

The browser extension leaves out private windows unless its own options and
the configuration both allow them, and tabs of the URL hosts that either
excludes. The extension's options can hold back all of an address but its site,
or the whole address. Titles are still sent, and often name the site or the
subject; leaving a host out is the only way to send nothing of it. A private
window can still be found
as "Firefox window", with nothing of what is in it. The contents of a page,
a document or a window are never read.

Page titles are held back for the browsers tfii knows: Safari, Firefox,
Chrome, Edge, Brave, Arc, Vivaldi, Opera and others, listed in each window
provider's `provider_values.rs`. A browser not listed, and a web page
installed as an app of its own on macOS, are listed with their titles, as
any other application is. On Windows such an app runs as its browser, and is
listed under the browser's name.

A page of an excluded host shown in an extension's own viewer is left out
only if the viewer's address names the page's; otherwise its tab is listed by
the title the viewer gives it.

## What is stored

Nothing. The registry lives in the daemon's memory and goes when a Thing
closes, when its provider ends, or when the daemon stops. There is no history
of activity (WR8). Nothing about a Thing is written to disk, and a test runs
a whole session and checks that no file under the user's folders gains any
of it (products/tfiid/TESTING.md).

The logs, in `~/Library/Logs/tfii`, hold event names, counts and reason
categories, never a title, URL, path or query (section 21). The panel keeps
its settings, such as the trigger and theme, and that it has explained the
permission, in its own user defaults; user
themes are read from `~/Library/Application Support/tfii/themes`. The
browser extension keeps the hosts, the private window choice and the choice of
how much to share, set on its options page, in the browser's own storage, and
nothing of what is browsed.

## What leaves the machine

Nothing. There is no telemetry, no account and no network service.

Installing with Homebrew, which comes with the next release, downloads the
package from GitHub, and Homebrew has settings and analytics of its own
(<https://docs.brew.sh/Analytics>). tfii takes no part in either.

## What each permission is for

On macOS, Accessibility and nothing else (WR15):

- **tfii-provider-macos-windows** reads window titles and raises windows. From
  macOS 27.3, which calls the permission System & App Protection Override, you
  may allow it some applications only: of any other, tfii lists the name and
  nothing else.

The daemon, the command line client and the native host need none, and nor does
the panel from macOS 27.3. To see the summon key's double tap, the panel is told
by macOS when a modifier key, such as Command, goes down or up, and how many keys
have been pressed, but never which. It keeps no record of either. Before macOS
27.3 the double tap works only once you allow the panel Accessibility
(docs/TROUBLESHOOTING.md); it watches no more with it than without. Screen
Recording, Input Monitoring and Full Disk Access are never requested.

## What tfii does not protect against

- Any program running as the same user can connect to the daemon and read
  the registry, as SECURITY.md states.
- A Thing's title is whatever its application chose to show. Apart from a
  known browser's window, tfii shows it as given, so a title holding something private is searchable while that
  window is open.
- Removing tfii does not remove its permission grants: macOS keeps them until
  the user removes them in System Settings (docs/TROUBLESHOOTING.md).
