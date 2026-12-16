# Implementation deviations: browser-bridge

Every departure in the browser extension and its native host from a contract,
from the project specification (`docs/SPECIFICATION.md`), or from the
engineering datum. Each entry gives the rule, what is done instead, the
reason, the author's decision and the covering test.

## DB1: no process id anchor on Windows

Recorded 13 December 2026.

**Rule departed from:** section 10: "the native host sends the browser's
process id as an anchor (the host's parent process)".

**What is done instead:** on macOS the host sends its parent's process id on
every `browser.window` Thing. On Windows it sends none, and removes any the
extension sent. The extension's bounds are kept only beside a process id
(DB6), so on Windows a browser window carries no anchor at all and the
associator does not link the bridge's windows to the window provider's.

**Reason:** the Rust standard library gives a parent process id only on Unix.
Even with one, Chrome and Edge on Windows start the host through `cmd.exe`, so
the host's parent there is `cmd.exe`, not the browser: the browser is the
parent's parent, which needs the same platform call to find.
On Windows it needs a Win32 call (`NtQueryInformationProcess`, or a
`CreateToolhelp32Snapshot` walk), which is `unsafe`, and the native host is not
on the `unsafe` allowlist (`repository_rules.rs`). Adding it there needs a
reason in the specification, which is the author's to give.

**Author's decision:** deferred, 13 December 2026, to the Windows provider work
(WE11), which reads process ids on Windows already.

**Covering test:**
`without_a_known_browser_process_id_one_the_extension_sent_is_removed` in
`native-host/tests/relay_behaviour.rs`.

## DB2: configuration at its defaults until the configuration file exists

Recorded 13 December 2026.

**Rule departed from:** section 10: private windows are indexed when
configuration enables it, and URL hosts are excluded by configuration.

**What is done instead:** the extension applies both rules
(`src/bridge-settings.ts`), but runs with the defaults: private windows
excluded, and no host excluded. Nothing yet reads a setting from the section
15 configuration file into the extension.

**Reason:** the configuration file's format is not yet specified, and the
path from it to the extension (through the native host) is not designed.

**Author's decision:** not accepted, 16 December 2026: the configuration
file is to be built and read (T28).

**Covering test:** `a private window and its tabs are never reported by
default`, `a private window is reported when the configuration enables it`, and
the three URL exclusion tests in `extension/tests/`.

## DB3: the provider id written in two places

Recorded 13 December 2026.

**Rule departed from:** datum 0.7: a value is kept in one place.

**What is done instead:** `bridge-values.json` holds `browser-bridge`, which
the extension and the native host both read; the daemon's
`BROWSER_BRIDGE_PROVIDER_ID` in `products/tfiid/src/lib.rs` holds it again.

**Reason:** products do not depend on each other, and the daemon reads no
file of this product. Moving the id to `shared/` is the coordinator's call.

**Author's decision:** accepted, 16 December 2026.

**Covering test:** none ties the two; the daemon's composition tests use its
constant and the native host's tests use the file's.

## DB4: each browser's application identity is fixed, not read

Recorded 13 December 2026.

**Rule departed from:** none outright; recorded because section 5 asks for
the application of each Thing, and the macOS and Windows window providers read
it from the running process.

**What is done instead:** the extension names its browser from what the
WebExtension API says (Firefox by `runtime.getBrowserInfo`, Edge and Chrome by
user agent brands) and gives a fixed bundle identifier or executable name for
each (`src/browser-identity.ts`). Another Chromium browser is named Chromium,
with Chromium's identity. Beta, developer and nightly channels, whose bundle
identifiers differ, are named as the stable browser.

**Reason:** an extension cannot read its browser's bundle identifier or
executable path.

**Author's decision:** accepted, 16 December 2026.

**Covering test:** `each supported browser is named by its own application on
each platform` and `an unrecognised Chromium browser is named Chromium rather
than as another browser`.

## DB5: no icons in the extension

Recorded 13 December 2026.

**Rule departed from:** none; recorded because a store listing needs icons.

**What is done instead:** the manifests name no icons, so each browser shows
its default extension icon.

**Reason:** the extension is loaded unpacked (Chromium) or as a temporary or
self distributed add-on (Firefox, WD14) for now; the tray icon's design (T19)
can be drawn at the sizes a store needs when one is chosen.

**Author's decision:** accepted, 16 December 2026, until the extension is
listed in a store.

**Covering test:** none.

## DB6: a window's bounds from the extension kept beside the process id

Recorded 13 December 2026.

**Rule departed from:** the coordinator's direction after test-T8's second
finding, that every anchor the extension sends, bounds included, is removed.

**What is done instead:** the relay refuses any Thing not of the bridge's
two kinds, removes every anchor from tabs, and removes a window's number and
title. It keeps a window's bounds from the extension, but only beside the
process id the host itself sets; with no process id (Windows, DB1) the
bounds go too.

**Reason:** the associator links Things only on an identifying anchor, a
window number or bounds (`associator.rs`); a process id only rules matches
out. With bounds removed, no browser window would ever be linked to the
window provider's, and section 10's process id anchor, whose stated purpose
is that link, would do nothing. A page cannot set a window's bounds.

**What it depends on:** a process id rules a match out only when both sides
carry one; an anchor carried by one side only neither helps nor hinders
(`anchors_match`, a deliberate rule of the registry's contract). So the
bounds are safe only while every provider that reports windows also sends a
process id: then a disagreeing process id stops a bridge window matching
another application's window. A window provider that sent no process id
could be associated with a bridge window whose bounds are equal to its own
and unique. None does today: the macOS window provider always sends one. The
registry test
`a_bridge_window_links_to_a_window_with_equal_bounds_and_no_process_id`
(`products/tfiid/crates/registry/tests/independent/associator_probes.rs`)
pins the one sided rule, so any change to it is deliberate, and the tracker
holds a follow-up to revisit this when a window provider without a process
id appears.

**Author's decision:** accepted, 16 December 2026; removing the bounds as
well would be a one line change in `anchored_thing`.

**Covering test:**
`a_windows_number_and_title_from_the_extension_are_removed_and_only_its_bounds_kept`
and `without_a_known_browser_process_id_one_the_extension_sent_is_removed` in
`native-host/tests/relay_behaviour.rs`.

## DB7: URLs sent only for web schemes

Recorded 13 December 2026.

**Rule departed from:** section 10: URLs are searchable metadata.

**What is done instead:** a URL is sent only when its scheme is `http:`,
`https:`, `ws:`, `wss:` or `ftp:`, whose host is the site shown and is
checked against the exclusion rules. `view-source:`, `blob:`, `jar:` and
Firefox's `about:reader` are unwrapped and judged by every URL they wrap,
case aside. Other `about:` pages are sent as they are. Every other scheme,
those with no host (`file:`, `data:`, `javascript:`) and those whose host is
not a site (`chrome:`, `edge:`, `moz-extension:`, `chrome-extension:`), keeps
the tab and its title but sends no URL. A URL wrapped more than four deep
cannot be judged, so its tab is not sent at all, title included, and the
count of such tabs is logged.

**Reason:** an exclusion rule names a host, and only these schemes carry
the site's host; for the rest no rule can be checked, and a `file:` path or
a `data:` URL may hold anything.

**Author's decision:** accepted, 16 December 2026.

**Covering test:** the URL tests in `extension/tests/identity-and-settings.test.ts`
and `a tab whose URL is wrapped too deep to judge is not reported, and is
counted in the log` in `extension/tests/browser-bridge.test.ts`.
