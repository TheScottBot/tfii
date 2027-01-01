# Actual contract evaluation: shared

The Plan stage record for The fuck is it? (`docs/SPECIFICATION.md`, revision 8),
as the engineering datum (version 2, 20 September 2026), Stage one, requires.
This file holds what every product shares: the environment, the reference
implementations, the protocol and its generators, the dependencies, and the
platform facts more than one product leans on. Each product's own record, under
`products/*/docs/evaluation/`, holds what only that product needs and points
here for the rest.

Since 1 January 2027 the project follows version 3.1 of the datum; what was
read and found for that is in `docs/evaluation/ACTUAL_CONTRACT_EVALUATION.md` at
the root. This record stays as it was written.

Phase findings and reproduction reports are appended as phases complete.

Every claim below says how it was obtained:

- **Read**: the agent read the source file, official page or local manual
  itself.
- **Read by delegate**: a subagent fetched the official page on the date given
  and quoted it. The fetch tool summarises pages, so quotes are near verbatim,
  and each load bearing one is checked again before the phase that relies on it.
- **Run**: the agent ran it for real, with the command recorded.
- **Not done**: named, with the reason.

## 1. Environment

Read on 10 December 2026, on the author's Mac.

| Item | Value | How |
|---|---|---|
| Operating system | macOS 27.2.1, build 26B7131 | Run: `sw_vers` |
| Hardware | Mac18,1, Apple M6, arm64 | Run: `sysctl -n hw.model machdep.cpu.brand_string`, `uname -m` |
| Rust | rustc 1.100.1 (20ddd0171 2026-11-25), cargo 1.100.1 (3acc79c0c 2026-11-05), rustup 1.29.3 | Run: `rustc --version`, `cargo --version`, `rustup --version` |
| Swift | Apple Swift 6.4.2 (swiftlang-6.4.2.1.9, clang-2100.4.1.1) | Run: `swift --version` |
| Xcode | Not installed. The active developer directory is the Command Line Tools at `/Library/Developer/CommandLineTools`, so `xcodebuild` is unavailable | Run: `xcode-select -p`, `xcodebuild -version` |
| Node | v26.14.0, npm 11.21.3, pnpm 12.26.0 | Run: `node --version` and the others |
| TypeScript compiler | Not installed globally (`tsc` absent); it would be a project dev dependency | Run: `command -v tsc` |
| GitHub CLI | 2.106.0 (2026-11-25) | Run: `gh --version` |
| Code signing identities | One matching identity, `"The Front Buttons Signing"` (SHA-1 `F17383F921D2DEC669453D419B3D79F1A2A5C23F`), reported `CSSMERR_TP_NOT_TRUSTED`; zero valid identities | Run: `security find-identity -p codesigning`, and with `-v` |
| Accessibility trust of the agent's shell | `false` | Run: a two line Swift script calling `AXIsProcessTrusted()`, which never prompts |

Browsers installed: Firefox and Safari. Chrome and Edge are not installed, so
experiment 5 cannot cover them until the author installs them.

Applications available for experiments 1 and 7, from `/Applications` and
`~/Applications`: GoLand, IntelliJ IDEA, PyCharm, Rider, RustRover, WebStorm,
Visual Studio Code, iTerm, Firefox, Safari, Claude, ChatGPT, Discord, Signal,
Spotify, GitKraken, Pages, Numbers, Keynote, Rectangle.

## 2. Reference implementations

Each repository was confirmed at its exact path and casing with
`gh api repos/OWNER/NAME` before cloning, then shallow cloned into the agent's
scratch directory, outside this repository.

| Repository | Commit | Commit date | Licence |
|---|---|---|---|
| `FtrOnOff/FtrIO` | `7e214d5b3d62d31333031413b43f69d9c7e65a7d` | 26 June 2026 | MIT |
| `FtrOnOff/ftrio-python` | `b95ec4e1feaf1b3c74a30a43edd5e03c90f7ad68` | 8 July 2026 | None declared to GitHub |
| `FtrOnOff/ftrio-rust` | `e814d40758eb3524d64e9e40688bb8c59de65989` | 9 July 2026 | MIT |

Read: `ftrio-rust` in detail (workspace manifest, `rustfmt.toml`, CI workflow,
error type, shared test support, test names, porting notes, changelog), since
the core here is Rust. The other two were confirmed and their commits recorded.

Taken from them:

- **A commented workspace manifest** with `[workspace.package]` and
  `[workspace.dependencies]`, so versions and the licence are stated once
  (datum 0.7). Comments say why a member exists or is excluded.
- **A declared `rust-version` proven by a CI job** that builds on exactly that
  toolchain, so the floor cannot silently rot.
- **`rustfmt.toml` with `max_width = 100`**, and CI running `cargo fmt --check`
  and `cargo clippy --all-targets -- -D warnings -D clippy::upper_case_acronyms`.
  This project adds clippy's pedantic group on top (specification WE1, strictest
  setting), with any allowed lint named and explained.
- **Test names are snake case sentences stating subject and behaviour**
  (`percentage_boundaries_are_deterministic`,
  `boolean_strategy_is_always_the_last_fallback`).
- **Shared test support in one module** (`tests/common/mod.rs`). Here, shared
  doubles and fixtures live under `shared/` (datum 0.7, Module B).
- **One error enum per failure family with named fields**
  (`ToggleError::DoesNotExist { toggle_key }`), each variant and field
  documented.
- **Comments explain why**, at the top of manifests and CI steps as well as in
  code.
- **Keep a Changelog** format with dated release sections.

Not taken:

- United States spelling in the references (`behavior`); datum 0.8 requires
  United Kingdom spelling.
- The reference CLI's `util.rs` module name; datum 0.5 forbids `util`.
- The reference CI runs on Ubuntu; this project's CI runs on a macOS runner
  (specification WE1).

## 3. Names (WD1)

Run on 10 December 2026:

| Check | Result |
|---|---|
| `zsh -c 'whence -a tfii tfiid'` | Nothing found, exit status 1. zsh has no builtin, function, alias or command of either name |
| `bash -c 'type tfii tfiid'` | Not found, both |
| `/bin`, `/sbin`, `/usr/bin`, `/usr/sbin`, `/usr/libexec`, `/System/Cryptexes/App/usr/bin` | No entry beginning `tfii` |
| `man -w tfii tfiid` | No manual entry for either |
| `launchctl print gui/501` | No service containing `tfii` |

Conclusion: nothing on this macOS install answers to `tfii` or `tfiid`. This
install is the author's own, not a stock image; a clean install check remains
for WE10.

## 4. Signing (WD12)

Read on 10 December 2026: The Front Buttons' `scripts/install-macos.sh` (lines
41 to 55) and `docs/SETUP.md` (lines 99 to 118).

Observed:

- The Front Buttons signs with a **self signed root certificate** named
  `The Front Buttons Signing`, created in Keychain Access with the type Code
  Signing, when that certificate is present; otherwise it signs ad hoc.
- It signs with `codesign --force --sign IDENTITY --identifier LABEL`, where the
  label is its LaunchAgent label, `io.github.thescottbot.the-front-buttons`.
- The certificate is present on this Mac and is reported
  `CSSMERR_TP_NOT_TRUSTED`, so `security find-identity -v` lists no valid
  identity. The Front Buttons' script greps without `-v`, so it still finds and
  uses the certificate.

Finding WF7 (raised against specification WD12 and section 16):

> WD12 says macOS keys permission grants to "identifier and signing team
> together". A self signed certificate has no Apple Developer team. Whatever
> the grant is keyed to for a self signed certificate (expected: the identifier
> and the certificate itself) is what experiment 4 must observe, and WD12's
> wording should name that rather than a team. Likely fix: reword WD12 to
> "identifier and signing certificate", after experiment 4 confirms it.

Open for the author: the identifier prefix for tfii executables. The Front
Buttons uses `io.github.thescottbot.`; the obvious choice is the same prefix
with `tfiid`, `tfii-provider-macos-windows`, `tfii-panel` and
`tfii-browser-native-host`, but identifiers are the author's to choose (batched
in section 9).

## 5. Platform reading: Apple

Detail, sources and quotes: `reading/apple.md` (read by delegate). Sources were
the Apple authored headers in the local macOS 27.2 SDK, developer.apple.com
reference pages, the AppKit 14 release notes, TN3127, the WWDC19 701 and WWDC23
10266 transcripts, the Apple Platform Security guide, and the local
`launchd.plist(5)` manual. Apple's developer forums were not read.

Checked again by the agent (Read, 10 December 2026): the comment above
`addGlobalMonitorForEventsMatchingMask:` in the SDK's `NSEvent.h` says
"Key-related events may only be monitored if accessibility is enabled or if
your application is trusted for accessibility access", and the header comments
for `CGPreflightListenEventAccess` and `CGRequestListenEventAccess` in
`CGEvent.h` are as the delegate quoted.

Conclusions accepted:

- Window titles come from `kAXTitleAttribute`; the window list's names need
  Screen Recording (WWDC19 701), confirming WF1.
- There is no public mapping from an accessibility element to a platform window
  number; `_AXUIElementGetWindow` is in no SDK header. The window provider's
  anchors cannot include a window number obtained through the public API.
- `kAXRaiseAction` has no documented semantics, and Apple gives no delivery
  guarantee for accessibility notifications. Experiments 1 and 2 decide both;
  the periodic resync in section 9 is the safety net.
- An ad hoc signature ties a grant to one exact build (TN3127), so experiments 3
  and 4 use the self signed certificate.
- `CGRequestListenEventAccess`, `IOHIDRequestAccess` with the listen type,
  `IOHIDManagerOpen` and `IOHIDDeviceOpen` on keyboards, and listen only event
  taps are Input Monitoring paths. None of them may be used (WR15).

Uncertainties:

- **Global key monitoring (Appendix A, WR15).** The `NSEvent` header and page
  say Accessibility; WWDC19 701 says listen only keyboard monitoring needs Input
  Monitoring and does not mention `NSEvent`. Nothing says whether modifier only
  events count as key related. Only experiment 7 settles it.
- **Grant attribution (WD2).** Apple defines the responsible process only for
  launch constraints, and says nothing about how privacy grants follow it, or
  who is responsible for a job launchd starts from a LaunchAgent.
  `AssociatedBundleIdentifiers` affects only the Login Items list. Only
  experiment 3 settles it.
- **Activation from the background (sections 8 and 9).** Since macOS 14,
  activation is a request; it is guaranteed only when an active application
  yields to the target. `NSApplicationActivateIgnoringOtherApps` "will have no
  effect". The window provider is a background process activating another
  application, which is the case Apple does not guarantee. Finding WF8 below.
- **The panel taking typing at once (section 13).** The pieces (non activating
  panel style, a `canBecomeKey` override, `makeKeyAndOrderFront`) are each
  documented, but not their combination for an agent application. A prototype
  in Plan or WE9 settles it.

Finding WF8 (raised against specification sections 8 and 9, and experiment 2):

> Section 9 has the window provider activate the owning application. Since
> macOS 14 a background process's activation request is not guaranteed to be
> honoured; only an active application yielding to another is. The panel, at
> the moment the user confirms a result, is the application that holds focus,
> so it may be able to yield activation, but the provider does not know the
> target's process, and the panel never sees one (identifiers are opaque).
> Experiment 2 must record whether the provider's activation is honoured on
> macOS 27.2 when the panel or a CLI terminal is frontmost. If it is not, the
> fix touches the contract (a yield step between consumer and provider) and
> must be settled before the WE5 freeze.

## 6. Platform reading: browsers

Detail, sources and quotes: `reading/browsers.md` (read by delegate). Sources
were the Chrome, Edge and MDN documentation and Extension Workshop, and, where
those are silent, Chromium source at `+/HEAD` and mozilla-central at tip on the
date read.

Conclusions accepted:

- **The host's parent is the browser's main process** in Chromium
  (`base::LaunchProcess`, which is `posix_spawn`, from browser process code)
  and in Firefox (`Subprocess.call` from the parent process). The process id
  anchor in section 10 is sound. Both browsers disclaim responsibility for the
  host, so the browser never holds a privacy grant on the host's account. Edge
  is assumed to match Chromium (its source is not public).
- **One host per connection, not per browser.** Each `connectNative` port is a
  host process: one per profile, more in split incognito. Siblings share a
  parent process id. This confirms the concurrent sessions of revision 8, and
  means the parent process id alone cannot tell two profiles' windows apart, so
  the associator declines rather than guesses.
- **One manifest per browser.** Firefox's native manifest schema has no
  `additionalProperties` and very likely rejects `allowed_origins`; the folders
  differ anyway. Per user folders: `~/Library/Application Support/Google/Chrome/NativeMessagingHosts`,
  `~/Library/Application Support/Microsoft Edge/NativeMessagingHosts` (stable
  channel), `~/Library/Application Support/Mozilla/NativeMessagingHosts`. The
  `path` key must be absolute in all three. This answers the Appendix A row on
  manifest locations, read from documentation; experiment 5 confirms it.
- **Arguments.** Chromium passes the caller's origin first and may append more
  (`--reconnect-command`, a connect id); Firefox passes the manifest path and
  the add-on id. The host must not assume a fixed count.
- **Framing.** A 32 bit length in native byte order, then UTF-8 JSON. Host to
  browser is at most 1 MB in all three; browser to host is 64 MiB (Chrome) or
  4 GB (Firefox). The host bounds both directions at 1 MiB.
- **Permissions.** `tabs` plus `nativeMessaging`, with no host permissions and
  no content scripts, gives title, URL and favicon only (section 10).
- **Private windows.** Keep the default `spanning` mode. Both browsers show
  private tabs only if the user allows the extension there; the extension then
  filters on `tab.incognito` by configuration.
- **Lifetime.** An open native port keeps a Chrome service worker alive (Chrome
  105 and later) and exempts a Firefox event page from idle unload. On any
  restart the extension reconnects, which is a new session (section 5).
- **One codebase.** Declare both `background.scripts` and
  `background.service_worker` (both browsers from version 121); background code
  avoids the DOM and registers listeners at top level. Firefox needs
  `browser_specific_settings.gecko.id`, which the Firefox host manifest's
  `allowed_extensions` must list exactly; Chromium pins its id with the `key`
  field. A build step emits one manifest per browser family.

Uncertainties:

- Whether `windows.update` with `focused` brings the browser forward on macOS
  27.2. Both browsers call the deprecated `activateIgnoringOtherApps` in their
  source; Apple says it now has no effect. Experiment 5 decides, and WF8 above
  applies here too.
- Chrome installed web apps may own windows from separate shim processes
  (lead, unverified).

## 7. Dependencies and generators (datum 0.13)

Detail for every candidate, with the datum 0.13 record: `reading/crates.md`
(read by delegate, with throwaway probes compiled and run). Nothing has been
added to any project; each dependency is added in the phase that needs it, with
this record as its justification.

Shortlist:

| Area | Choice | Licence | Notes |
|---|---|---|---|
| macOS bridging | `objc2` 0.6.5, `objc2-foundation`, `objc2-app-kit`, `objc2-core-foundation`, `objc2-application-services` 0.3.2 | MIT, or Zlib OR Apache-2.0 OR MIT | Every accessibility function is `unsafe fn`, the `kAX` string constants are absent, and `AXObserver::create` needs the `libc` feature. A thin safe wrapper inside `products/provider-macos-windows` holds all of it, which is the unsafe allowlist entry. One dominant maintainer. `cocoa` is deprecated by its own maintainers |
| Fuzzy matcher (WD8) | `frizbee` 0.13.0, or `nucleo-matcher` 0.3.1 | MIT; MPL-2.0 | See experiment 6 and decision D4 |
| Schema to Rust | `typify` 0.10.2 | Apache-2.0, a build tool | Probe: closed objects become `deny_unknown_fields`, `oneOf` on a constant becomes a tagged enum, string bounds become checked newtypes. Adjacent tagging for JSON-RPC's `method` beside `params` is not yet probed |
| Schema to TypeScript | `json-schema-to-typescript` 16.0.0, plus `ajv` 8.20.0 for bounds at run time | MIT | Types carry no bounds, so validation compiles from the same schema |
| Schema to Swift | None suitable | | `quicktype` merges tagged unions into optionals, accepts unknown fields and, with `--just-types`, writes wrong raw values. Decision D1 |
| Wire | `serde` 1.0.230, `serde_json` 1.0.157, `tokio-util` 0.7.20 `LinesCodec::new_with_max_length` | MIT OR Apache-2.0; MIT | An over long line ends a `FramedRead` stream, which suits the protocol: answer with an error and close. A thin in house JSON-RPC layer rather than `jsonrpsee` (no Unix socket line transport, about 95 crates) |
| Runtime and socket | `tokio` 1.54.1 | MIT | `UnixStream::peer_cred` returns the peer's effective user id on macOS without `unsafe` in this project, so `ipc` needs no allowlist entry. The process id it also returns is reusable and is never used to authorise. The standard library's `peer_cred` is still unstable in 1.100.1 |
| Directory events on macOS (T41) | `nix` 0.32.0, `event` feature only, in `tfii-client` | MIT | A safe `kqueue`. Full datum 0.13 record in the tracker's T41 section |
| Program identity on macOS (T78) | `security-framework` 3.7.0, `core-foundation` 0.10.1, in `tfii-program-identity`; `nix` 0.32.0, `socket` feature, in `tfiid-ipc` | MIT OR Apache-2.0; MIT | Safe code signing checks and the peer's audit token. Full datum 0.13 record in the tracker's T78 section |
| Tests | `proptest` 1.12.0; `bolero` 0.13.7; `insta` 1.49.0 | MIT OR Apache-2.0; MIT; Apache-2.0, dev only | `cargo-fuzz` needs nightly. Decision D5. `jsonschema` 0.61.2 (MIT, dev only, default features off) validates the command line's machine output against the schema file itself, independent of the generated types (T6) |
| Drawn panel text (WE14, T17, T52, T53) | `harfrust` 0.16.2 (over `read-fonts` 0.47.0), `unicode-bidi` 0.3.18, `png` 0.18.1 | MIT; MIT OR Apache-2.0; `yoke` and `zerofrom`, under `read-fonts`, Unicode-3.0 | Pure Rust, no platform code. `harfrust` shapes text and reads untrusted font files, and `png` reads the images inside colour emoji fonts, so all are fuzzed (`font_bytes`), with overflow checks on. `harfrust` replaced `rustybuzz` 0.20.1, which is archived, and `ttf-parser` 0.25.1, which is unmaintained. Full datum 0.13 records in the tracker's T17, T52 and T53 sections |
| Checks | `cargo-deny` 0.22.3; workspace `unsafe_code = "forbid"` with one allowed module plus a path check; `jscpd` 5.4.3; `typescript-eslint` 8.75.0 | MIT OR Apache-2.0; MIT; MIT | `typescript-eslint` requires TypeScript below 6.1, so TypeScript is pinned to 6.0.3. `jscpd` finds duplicates within one language only. Decision D3 |

Finding WF9 (raised against specification section 3 and WD5): no Swift
generator found keeps the schema's strictness, so section 3's rule that no
language writes cross boundary types by hand cannot be met in Swift with an
existing tool. Decision D1.

Finding WF10 (raised against WE1): no tool found detects duplication across
languages; `jscpd` works within each language. Decision D3.

## 8. Experiments

| Experiment | Status |
|---|---|
| 1. Accessibility window enumeration | Not done: needs a probe granted Accessibility by the author. The probe is built (below) |
| 2. Raise across Spaces and from minimised | Not done: needs the same grant. Also carries WF8 |
| 3. Grant attribution, daemon launch versus LaunchAgent | Not done: needs the author to grant and observe System Settings |
| 4. Grant survival across rebuilds | Not done: needs experiment 3's build |
| 5. Extension in Chrome, Edge and Firefox | Not done: Chrome and Edge are not installed |
| 6. Search latency at 5,000 Things | Run, below. The idle CPU half is not done: it needs the window provider |
| 7. Global monitor permissions and double tap | Not done: needs the author to observe prompts and grant |

### Probe for experiments 1 and 2

A throwaway Swift command line probe, `ax_windows_probe`, with `list`, `raise`
and `watch` modes, using only `AXUIElementCreateApplication`,
`kAXWindowsAttribute`, `kAXTitleAttribute`, `kAXMinimizedAttribute`,
`kAXMainAttribute`, `kAXSubroleAttribute`, `kAXRaiseAction`,
`NSRunningApplication.activate()` and `AXObserver`. Compiled with
`swiftc -O` (Swift 6.4.2).

Run untrusted from the agent's shell on 10 December 2026: `trusted false`, and
every regular application answered `kAXWindowsAttribute` with `apiDisabled` and
zero windows. No prompt appeared. This is the signal the window provider maps to
degraded status (section 9).

### Experiment kit for 1, 2, 3, 4 and 7

Built on 10 December 2026 in the agent's scratch directory, for the author to
run: a provider probe (the probe above plus a `trust` mode that reports trust,
process ids and path, prompting only when asked), a daemon probe that launches
the provider probe as its child and calls no Accessibility API itself, and an
agent application panel probe that installs a passive global monitor for
modifier and key events and reports `AXIsProcessTrusted`,
`CGPreflightListenEventAccess` and `IOHIDCheckAccess` for the listen type. The
panel probe records that a key went down, never which key. Probes are signed
with probe only identifiers (`io.github.thescottbot.tfii-probe-provider`,
`-daemon`, `-panel`), and launchd jobs are loaded from the kit's folder with
`launchctl bootstrap` and unloaded with `bootout`, so nothing persists.

Run by the agent, ad hoc signed so no key prompt reached the author, on 10
December 2026:

- `codesign -d -r-` on each ad hoc probe: the designated requirement is the
  code hash alone (for example `cdhash H"679aaeb23accad91557bb375d4e5615fbf39ec84"`).
  This is TN3127's statement observed: an ad hoc grant cannot survive a
  rebuild.
- The provider probe as its own launchd job: `trusted=false`, parent process id
  1. Under the daemon probe's job: `trusted=false`, parent process id the
  daemon's. These are the two launch paths experiment 3 compares.
- `list` as a launchd job, untrusted: `apiDisabled` for every application, as
  from the shell.
- The panel probe was built but not run, because installing its monitor may
  raise a permission prompt that the author must observe (experiment 7).

Run by the author with the kit signed by The Front Buttons Signing, 10 December
2026, 20:04 to 20:16, with the agent reading the TCC log (`log show`,
subsystem `com.apple.TCC`):

- Signing (WF7): every probe's designated requirement is `identifier "…" and
  certificate leaf = H"f17383f921d2dec669453d419b3d79f1a2a5c23f"`, with no team
  identifier.
- Experiment 3, attribution (WD2): when the daemon probe launched the provider
  probe as its child, tccd logged the provider's Accessibility request with
  `responsible={… identifier=io.github.thescottbot.tfii-probe-daemon …}` and
  `AUTHREQ_SUBJECT: subject=…/daemon_probe`. The grant attaches to the
  launching parent, not the process that calls the API. A provider launched by
  the daemon would put the daemon in the Accessibility list.
- Bare executables are listed under Accessibility by file path
  (`identifier_type=Path`), with the code requirement recorded when first seen.
  `tccutil reset Accessibility IDENTIFIER` refuses them (OSStatus -10814, no
  such bundle identifier); they can be removed only with the minus button.
- A stale entry: the agent's ad hoc run created path entries whose recorded
  requirement was a code hash. After rebuilding with the certificate, both
  entries stayed switched on in System Settings but tccd logged `Failed to
  match existing code requirement` and every probe reported `trusted=false`.
  System Settings gives no sign of this.
- Experiment 3b: with the stale entries removed by hand, the provider probe as
  its own launchd job (parent process id 1) prompted, the author switched on
  provider_probe, and the next run reported `trusted=true`.
- Experiment 4 (WD12): after a rebuild (stamp 20261210T201515 to
  20261210T201555, so a different code hash), the provider probe still
  reported `trusted=true` with no change in System Settings. A grant to the
  identifier and self-signed certificate survives a rebuild.
- Experiment 7, first look: with nothing granted, the panel probe's
  `addGlobalMonitorForEvents` call returned a monitor, and tccd logged an
  Accessibility prompt for `io.github.thescottbot.tfii-probe-panel`.
  `IOHIDCheckAccess` for the listen type moved from 2 (unknown) before the
  first run to 1 (denied) before the second. The only events received were
  left Command changes about 1.5 and 5 seconds after launch, the same in both
  runs; the author's modifier taps during the 180 second run were not
  received. To be repeated with the panel probe granted Accessibility.
- Experiment 1, enumeration, 20:17, provider probe trusted, as its own launchd
  job: 14 regular applications, 23 windows, every application `success`,
  including one with no windows. Finder reported a window with no title and an
  unknown subrole, probably the desktop, which the provider must filter out.
  Over 60 seconds of watching, AXObserver delivered title, focus, minimise and
  restore notifications; Discord and Firefox each changed title dozens of times
  a minute, so the provider must coalesce updates before publishing them. No
  window created or destroyed notifications were seen; whether the author
  opened or closed a window in that minute is not recorded.
- Experiment 2, raise, from the provider probe as a launchd job with no user
  interface, with the author's terminal frontmost (the author's report): a
  minimised RustRover window was restored and came to the front; a Spotify
  window on another Space came forward and macOS switched to that Space; a
  full screen GitKraken window came forward on its own Space. In each case the
  application became active and took typing at once. So the WF8 concern, that
  background activation is not guaranteed since macOS 14, did not occur here
  for a trusted Accessibility client using `NSRunningApplication.activate()`
  with `kAXRaiseAction`. The provider should still report a raise that fails
  to activate, rather than assume.
- Installing the panel: with the panel probe application in the kit's folder
  under `/private/tmp`, adding it under Accessibility with the plus button did
  nothing visible; tccd logged `bundleRecordWithBundleIdentifier failed …
  kLSApplicationNotFoundErr` and System Settings `Failed to find application
  for bundle_id`. Registering it with `lsregister -f` in place did not help.
  Copied with `ditto` to `~/Applications` and registered there, it appeared in
  the list as tfii probe panel at once. The panel must be installed in an
  Applications folder for its grant to be possible.
- Experiment 7, rerun at 20:27 with the panel probe granted Accessibility only,
  Input Monitoring never granted: `accessibilityTrusted=true`,
  `CGPreflightListenEventAccess` true, and `IOHIDCheckAccess` for the listen
  type 0 (granted), from the first line to the last. The Accessibility grant
  alone gave the passive global monitor both modifier changes and key downs,
  in every application tried. Every double tap of every candidate modifier was
  received: Right Option (61), Right Command (54), Left Command (55), Left
  Option (58), Left Control (59), Right Shift (60) and Left Shift (56). Press
  to press intervals within a double tap ran from about 110 to 280
  milliseconds, release to next press from about 50 to 140 milliseconds, so a
  350 millisecond window would have caught every one.
- Clashes, the author's report: the Claude desktop application reacts to a
  double tap of Option. With iTerm2 frontmost, a double Option at first did
  nothing visible (the Claude application did not appear); after Secure
  Keyboard Entry was turned on, a double Option brought the Claude application
  up, and it went on doing so after Secure Keyboard Entry was turned off
  again. The probe's log shows double taps received throughout the run; which
  log lines fall in which iTerm2 state was not recorded, so whether Secure
  Keyboard Entry hides modifier changes from a passive monitor was settled by a
  repeat.
- Experiment 7, Secure Keyboard Entry repeat at 20:36, iTerm2 frontmost, in
  three rounds (off, on, off): the log shows three bursts of double taps, at 3
  to 11, 16 to 22 and 27 to 34 seconds, each with every modifier including
  Right Option (61). Modifier changes reached the passive monitor with Secure
  Keyboard Entry on. Key downs appear in the first and third bursts and none in
  the second, which fits Secure Keyboard Entry withholding key downs but not
  modifier changes; the round boundaries are inferred from the gaps, not
  timed, so this part is suggestive only. A double tap of a modifier needs
  only modifier changes, so Secure Keyboard Entry does not stop the panel's
  summon.
- Experiment 7, its first look repeated on macOS 27.3.1, 30 December 2026, with
  a new test app of its own identifier, an ordinary application with a window.
  `AXIsProcessTrusted` and `CGPreflightListenEventAccess` were false throughout.
  Its global monitor, which asked for modifier changes and key downs, received
  58 modifier changes and no key down, while
  `CGEventSource.counterForEventType(.combinedSessionState, eventType:
  .keyDown)` rose by 160. With 54 of the changes the count had not moved since
  the change before; with 4 it had. This differs from the first look on 27.2.1
  above, which received a few changes of left Command and nothing after. That
  look has not been repeated on 27.2, and the count was not read there. Not
  recorded: whether macOS showed a prompt when the test app started, whether
  the count moves with Secure Keyboard Entry on, and how it treats repeats,
  which `CGEventSource.h` says are not counted.

### Experiment 8 kit, and a first result

Added to the kit on 10 December 2026: an agent application hotkey probe
(`io.github.thescottbot.tfii-probe-hotkey`), installed into `~/Applications`
by its run script, that registers Option Shift K, Option Space and Command
Space with `RegisterEventHotKey` and logs each press with the frontmost
application. Option Shift K types the Apple logo character if the frontmost
application also receives it.

Run by the agent for four seconds, ad hoc signed, nothing granted: the
handler installed, all three registrations returned 0, no permission was
reported held before or after, and no prompt was logged. Command Space
registered without error although Spotlight binds it, so registration does not
report a clash with a macOS shortcut; which one receives the press is for the
author's run. Section 13's statement that registration fails for a chord
another application holds is therefore unconfirmed.

Run by the author at 20:48, signed with the certificate, nothing granted
(`accessibilityTrusted=false`, `listenEventPreflight=false` throughout), for
120 seconds:

- No permission dialog. All three registrations returned 0.
- Option Shift K was delivered to the probe, press and release, 25 times
  across RustRover, Claude, ChatGPT and Firefox as the frontmost application,
  and no Apple logo character appeared in any text field (the author's
  report): a registered chord that nothing else holds is delivered to the
  registering application and withheld from the frontmost one.
- Option Space was delivered to the probe, and ChatGPT's mini window also
  opened. Command Space was delivered to the probe, and Spotlight also opened.
  When another application or macOS already binds a chord, both receive it,
  and registration reports nothing.
- So a key chord needs no permission, and a clash cannot be detected from
  registration; only the clash table can warn of one.

### Clash table for the author's applications (WF5, WF13)

Read on 10 December 2026, from the author's own preferences (`defaults` and
the Claude desktop `config.json`, keys only) and from vendor documentation.
Applications from experiment 1's list. Forum posts are recorded as such and are
not ground truth (datum 0.2).

| Double tap | Bound by | Default or configured | Source |
|---|---|---|---|
| Option (either side, as documented) | Claude desktop quick entry | Default; no custom shortcut saved on the author's Mac, and seen to react in experiment 7 | Claude support article "Use quick entry with Claude Desktop on Mac" |
| Shift | JetBrains IDEs: Search Everywhere | Default; no custom keymaps on the author's Mac (IntelliJ IDEA, GoLand, WebStorm, RustRover) | JetBrains macOS default keymap |
| Control | JetBrains IDEs: Run Anything | Default, as above | JetBrains macOS default keymap |
| Command (left, right or either) | macOS Type to Siri or Siri | An option in Apple Intelligence and Siri settings, not seen set on the author's Mac, and nothing reacted to double Command in experiment 7 | Third party guides and Apple Community posts only; no Apple Support page found |
| Fn or Globe | macOS dictation | An option in Keyboard settings; not a candidate summon key | Apple Support, "Dictate messages and documents on Mac" |

No double tap binding was found for iTerm2 (no hotkey window configured),
Firefox, GitKraken, Spotify, Discord, ChatGPT (its shortcut is Option and
Space, a chord), Rectangle, Dropbox, KensingtonWorks or Finder. Sticky Keys,
which five presses of Shift can toggle, is off. JetBrains offers a "Disable
double modifier key shortcuts" setting; Claude desktop offers Option and Space
instead of the double tap. Command is the only candidate modifier with no
binding active on the author's Mac.

### Experiment 6: search latency (run)

Run on 10 December 2026, release build, on the hardware in section 1. Throwaway
crate `probe-exp6` with `frizbee` 0.13.0 and `nucleo-matcher` 0.3.1.

- Registry: 5,000 synthetic Things from a fixed seed (no real data, datum 0.17
  item 17): titles of two to five words from a fixed word list, eight
  applications, a URL for browser tabs, an alias on one Thing in fifty, plus the
  five rows of the section 7 table.
- Search: each of the four section 7 fields matched separately, weighted 8, 6,
  3 and 2 in section 7's order, best weighted field per Thing, sorted, top 20
  kept. Twenty queries of one to sixteen characters, twenty repetitions, 400
  searches per matcher, timed from query to ranked list.

| Matcher | p50 | p95 | Max |
|---|---|---|---|
| `frizbee` 0.13.0 | 180 µs | 217 µs | 275 µs |
| `nucleo-matcher` 0.3.1 | 363 µs | 524 µs | 590 µs |

A second run gave the same order of magnitude (`frizbee` p95 326 µs,
`nucleo-matcher` 521 µs). Both are about two orders of magnitude inside the
Appendix A guidance of 20 milliseconds at the 95th percentile, so latency does
not decide WD8.

Ranking for `stopbath`, top results:

| Rank | `frizbee` | `nucleo-matcher` |
|---|---|---|
| 1 | stopbath (Terminal · Session) | StopBath (GoLand · Project) |
| 2 | StopBath (GoLand · Project) | StopBath / Actions (Firefox · Browser tab) |
| 3 | StopBath / Actions (Firefox · Browser tab) | stopbath (Terminal · Session) |
| 4 | StopBath documentation (Edge · Browser tab) | StopBath documentation (Edge · Browser tab) |

`SPEC.md` (GoLand · StopBath · Editor tab) is returned by neither.

Finding WF11 (raised against specification section 7 and WE4):

> The section 7 table includes `SPEC.md`, which relates to the query only
> through its parent's title, but section 7's matched fields are title,
> aliases, searchable metadata and application name, with no parent. And WE4
> requires every row to rank as written, which places `SPEC.md`, a parent only
> match, above `stopbath`, an exact title match. No weighting of section 7's
> fields can produce that order. Decision D2.

## 8a. Finding for WE1

Finding WF12 (raised against WE1 and `docs/SPECIFICATION.md`), run on 10
December 2026 with a scan for runs of two or more hyphens outside table
separator rows and command line flags:

> The specification's section 3 architecture diagram (lines 117 and 124,
> drawn with plus signs and hyphen runs) and the horizontal rule before the
> closing tagline (line 674) are hyphen runs that datum 0.8 does not exempt, so
> the WE1 prose and typography scan will fail on the specification itself.
> Likely fix, for the author: draw the diagram's horizontal lines with another
> character, and drop the rule or use `***`.

(Note of 10 December 2026, WE1: the quotation above now describes the
diagram's characters instead of reproducing them, because the WE1 typography
scan reports long hyphen runs even inside code spans. The finding is
unchanged; WF12 was resolved in revision 12.)

## 9. Decisions still needing the author

Asked in the datum's five part form in the agent's reply of 10 December 2026,
numbered D1 to D6 there, and recorded here with their answers when given.

| Item | Blocks | Status |
|---|---|---|
| D1. Swift types without a strict generator (WF9) | WE2, WE9 | Decided: a small generator of the project's own under `shared/` emits strict Swift `Codable` types from the schema |
| D2. The StopBath fixture and parent matching (WF11) | WE4 | Decided: parent titles become a fifth matched field at the lowest weight; WE4's rank as written becomes explicit constraints |
| D3. Cross language duplicate detection (WF10) | WE1 | Decided: `jscpd` within each language; the cross language gap is recorded as deviation DV1 in `shared/IMPLEMENTATION_DEVIATIONS.md`, covered by the generated type drift check |
| D4. Fuzzy matcher (WD8) | WE4 | Decided: `frizbee`; tie breaks belong to `search`'s ranking |
| D5. Nightly toolchain for fuzzing and memory analysis | WE1, WE2 | Decided: one CI job on a pinned nightly toolchain runs Miri over the codec and grammar tests and a short fuzz run; everything else builds on stable |
| D6. Signing identifiers for tfii executables (WD12, WF7) | Experiments 3 and 4, WE10 | Decided: `io.github.thescottbot.tfiid`, `io.github.thescottbot.tfii-provider-macos-windows`, `io.github.thescottbot.tfii-panel`, `io.github.thescottbot.tfii-browser-native-host` |

Decided on 10 December 2026. The author's answer, in full, to the six questions
as asked in the agent's reply: "Accept recommendations". That one answer is the
only record of the decisions; each row above states the recommendation it
accepted. Applied to the specification as revision 9.

Author actions needed before the remaining experiments:

- Install Chrome and Edge (experiment 5).
- Grant Accessibility to the signed probes when asked (experiments 1, 2, 3, 4
  and 7), and report what System Settings shows.

## 10. WE1: workspace and checks (in progress)

### Dependency record (datum 0.13)

| Field | `serde_json` 1.0.157, in `tfii-repository-checks` only |
|---|---|
| Behaviour | Parses the JSON that `cargo metadata` prints, for the dependency direction check |
| Why not the standard library | Rust's standard library has no JSON parser |
| Maintenance | Already shortlisted in section 6 for the wire format; actively maintained |
| Licence | MIT OR Apache 2.0 |
| Size and platforms | Small, pure Rust, every platform the workspace builds on |
| Security | Reads only Cargo's own output on the developer's machine or runner |
| Test strategy | The check's unit test parses a fixed metadata document |
| Replacement cost | One function, `parse_cargo_metadata` |

### Planted violations

Each check's unit tests were written first and seen to fail against stubs that
found nothing (22 of 34 tests failed, every one a planted violation; the 12
that passed were acceptance cases), then the checks were implemented until all
passed. Three typography tests added later (a bare end of options marker in a
Markdown code span, a long hyphen run in a code span, and a Rust string that
looks like a comment) were written together with their fix; the real tree run
just before had failed on exactly the first and third cases, which stands as
their failing run.

On 10 December 2026 the agent copied the working tree to a scratch directory,
planted the violations WE1 lists, and ran `target/debug/tfii-repository-checks
all` there; it exited 1 and reported each one:

| Planted | Reported |
|---|---|
| An en dash in a Markdown file | `en or em dash` at line 1 |
| `unsafe` in `registry` | `unsafe outside the allowlist` at line 7 |
| `search` importing `ipc` | `dependency direction: tfiid-search must stay pure` |
| One product depending on another (the CLI on the registry) | `dependency direction: tfii-cli depends on tfiid-registry` |
| A function named `run` | `forbidden name` |
| The same file in two products | `duplicate file` |

A duplicated block was planted the same way, in a second scratch copy, and
`jscpd .` run there with the committed `.jscpd.json`: it exited 1 and reported
both plants:

| Planted | Reported |
|---|---|
| The repository checks' `check_generated_files` function copied into the CLI | `Clone found (rust)`, 31 lines, 204 tokens |
| Two identical Swift functions in the panel | `Clone found (swift)`, 8 lines, 75 tokens |

On the real tree it reports no clones and exits 0.

A hand edit to a generated type was planted once WE2 added the first generator
(section 11): a field added to `Bounds` in a scratch copy's
`shared/rust/tfii-protocol/src/generated.rs`. The drift check reported line 29,
where the field was planted, and exited 1. Every planted violation WE1 lists
has now been reported on a real tree.

### Dependency record (datum 0.13): `jscpd`

| Field | `jscpd` 5.4.3, a development tool only, pinned in `package.json` and `pnpm-lock.yaml` |
|---|---|
| Behaviour | Finds blocks of 50 or more tokens repeated within Rust, Swift, TypeScript and C# (`.jscpd.json`); exits 1 on any clone |
| Why not write it | A token level clone detector for four languages is a project of its own; deviation DV1 already names this tool |
| Maintenance | Release 5.4.3 is current; version 5 is a native rewrite |
| Licence | MIT |
| Size and platforms | Two packages: the 17 KB launcher and one native binary for the platform (9.1 MB on Apple silicon); no other dependencies |
| Security | Runs on the developer's machine and the CI runner, reading the tree; ships in nothing |
| Test strategy | The planted Rust and Swift clones above |
| Replacement cost | One CI job and one configuration file |

### Findings

- The typography check exempts, inside Markdown code, any two hyphen token,
  including the bare end of options marker; datum 0.8 exempts command line
  flag tokens, and inside code a double hyphen cannot be a mangled dash. Longer
  runs are still reported there.
- Spelling is checked in prose only: Markdown outside code, quotations and
  block quotes, and comments in source and configuration. Names in code follow
  the interfaces they use. Quoting someone else's text keeps its spelling.
- The binary is run directly in CI and documents, because passing arguments
  through `cargo run` needs a bare double hyphen in prose.
- `pnpm-lock.yaml` is named in `VENDORED_PATHS`, because pnpm writes it in
  full and opens each YAML document with three hyphens.
- The TypeScript project moves to WE8 (revision 14): no TypeScript exists
  before the extension. WE2's schema generators for TypeScript, which WD5
  names (`json-schema-to-typescript` and `ajv`), are needed only when the
  extension consumes the types, so they come with it.
- The author approved WE8's TypeScript dependencies on 12 December 2026:
  `typescript` 6.0.3, `typescript-eslint` 8.75.0, `json-schema-to-typescript`
  16.0.0 and `ajv` 8.20.0, as evaluated above. Tests use Node's built in
  `node:test` and builds use plain `tsc`, so no test runner or bundler is
  added; the browser API type definitions get their own record when WE8
  starts.
- Finding for the author: the help text of `jscpd` 5.4.3 documents an
  experimental `--semantic` mode that compares functions across languages
  using a code embedding model (a 548 MB download by default). That bears on
  WF10 and DV1, which say no tool was found for duplication across languages.
  It is not adopted: it is experimental, needs a large model download, and
  scores similarity rather than proving duplication, so it could not gate CI
  reliably. It could be trialled later as an advisory report.
- Datum Module B forbids identical same named files, while Part 2 requires a
  `LICENSE` in every product directory, which would be identical. For WE10,
  the owner of the documents: either an exemption in
  `DUPLICATE_FILE_NAME_EXEMPTIONS` with a deviation record, or product licences
  that differ (for example by naming the product).

## 11. WE2: protocol schema and codec (in progress)

### What was built

- `shared/protocol/tfii-protocol.schema.json`: JSON Schema 2020-12, the source
  of every message: hello for both roles, eight requests, five notifications,
  eight results and the error object, with Things, providers, focus outcomes
  and the change feed. Its rules, wire format and version rules are in
  `shared/protocol/README.md`.
- `shared/protocol/examples/valid-messages.ndjson`: 34 valid messages, every
  method, every result and each alternative of every choice.
- `shared/rust/tfii-rust-codegen`: checks the schema's rules, then generates
  the Rust types with `typify` and formats them with rustfmt.
- `shared/rust/tfii-protocol`: the generated types (committed, checked by the
  drift check), the two bounded types, the codec and version negotiation.
- `shared/rust/tfii-protocol/fuzz`: the codec's cargo-fuzz target, run by the
  nightly CI job.

### Tests first

Each module's tests were written first and seen to fail against stubs:

| Module | Failed against the stub | Passed against the stub, by coincidence |
|---|---|---|
| Schema rules | 9 of 11 | the committed schema, and constants needing no bound (the stub found nothing) |
| Nested definitions rule | 1 of 2 | the accepted case |
| Generator | 2 of 2 | |
| Bounded types | 2 of 5 | the three acceptance cases |
| Codec and version negotiation | 14 of 24 | refusals the stub's blanket refusal satisfied, fixture coverage, and equal versions |
| Duplicate code exclusions | 2 of 3 | the accepted case |
| Typography, end of options in configuration | 1 of 1 | |

Then the real tree: 25 protocol tests, 15 generator tests and 42 repository
check tests pass, clippy passes with warnings as errors, and the generator
reproduces the committed file exactly.

WE2's required tests:

| Required | Test |
|---|---|
| Every message round trips | `every_valid_message_round_trips`, over every fixture, with `the_fixtures_cover_every_method_and_both_kinds_of_response` failing if a method has none |
| Unknown fields refused | `unknown_fields_are_refused_at_every_level`: in params, in the envelope, and inside a Thing |
| Unknown methods refused | `unknown_methods_are_refused_and_keep_the_request_id`, for a request and a notification |
| Oversized lines refused | `a_line_over_the_limit_is_refused_before_parsing`, and `a_line_exactly_at_the_limit_is_parsed` |
| Missing required fields refused | `missing_required_fields_are_refused` |
| Version negotiation | equal, a minor ahead on either side, and a major mismatch |
| A fuzz harness on the codec | the cargo-fuzz target `decode_line`; on stable, `truncated_and_corrupted_fixtures_never_panic` cuts every fixture at each byte and changes each byte |

### Fuzz run and Miri (12 December 2026)

With the author's approval, the pinned `nightly-2026-12-09` toolchain (rustc
1.102.0-nightly, 438 MB with Miri) and `cargo-fuzz` 0.13.2 were installed.

- Fuzz run: `cargo +nightly-2026-12-09 fuzz run --fuzz-dir
  shared/rust/tfii-protocol/fuzz decode_line` with `-max_total_time=300`,
  the corpus seeded with the 34 example messages. 20,340,904 inputs in 301
  seconds, about 67,600 a second; coverage grew from 3,494 to 7,306 edges and
  the corpus from 34 to 3,667 inputs. No crash, no failed assertion, and no
  crash file written. The target asserts that anything decoded
  encodes, and that decoding its encoding gives the same encoding.
- Miri: `cargo +nightly-2026-12-09 miri test -p tfii-protocol -p
  tfiid-search` passed 22 tests and found no undefined behaviour. The three
  tests of the 4 MiB limit are ignored under Miri, with that reason in the
  code: they test a size, not memory safety, and are too slow there.

### Dependency records (datum 0.13)

Each was shortlisted in section 7, with its reading in `reading/crates.md`.

| Dependency | Where | Behaviour | Licence | Replacement cost |
|---|---|---|---|---|
| `typify` 0.10.2, pinned exactly | `tfii-rust-codegen`, a build tool | Schema to Rust types (WD5) | Apache 2.0 | The generator crate; the generated file stays |
| `schemars` 0.8.22, pinned exactly | `tfii-rust-codegen` | The schema model `typify` 0.10 reads its input as | MIT | Goes with `typify` |
| `serde` 1.0.230 with derive | `tfii-protocol` | The generated types' serialisation | MIT OR Apache 2.0 | None practical; every generator targets it |
| `serde_json` 1.0.157 | `tfii-protocol`, `tfii-rust-codegen` | JSON reading and writing | MIT OR Apache 2.0 | As above |
| `libfuzzer-sys` 0.4.13, pinned exactly | the fuzz crate only, never shipped | libFuzzer's driver for `cargo fuzz` | (MIT OR Apache 2.0) AND NCSA | The one fuzz target |

None ships beyond `serde` and `serde_json`, which the daemon, providers and
clients need anyway. `typify` brings `syn`, `quote`, `proc-macro2`, `heck`,
`regress` and others into the generator's build only.

### Bounds for the author (Appendix A)

Accepted by the author on 12 December 2026, in the words "Accept those sizes".
The schema holds these values; the schema itself stays provisional until WE5
freezes it.

| Value | Proposed | Why |
|---|---|---|
| Largest message | 4 MiB | A snapshot part of 1,000 ordinary Things fits many times over; a part at every maximum does not, and is refused when encoded |
| Thing id | 512 characters | Provider id, epoch and local id, joined |
| Local id | 256 characters | Room for a path as a durable id |
| Provider id | 128 characters | |
| Kind | 64 characters | Namespaced names such as `macos.window` |
| Title, and an anchor's window title | 1,024 characters | Long window and tab titles |
| Display name | 128 characters | |
| Instance label, client name | 64 characters | |
| Bundle identifier | 255 characters | Apple's limit for bundle identifiers |
| Metadata entries per Thing | 32 | |
| Metadata name | 64 characters | |
| Metadata value | 4,096 characters | Most URLs; a longer one is cut by its provider |
| Icon image | 16 KiB PNG, 22,000 characters of base64 | A small icon; larger icons are named by bundle or symbol |
| System symbol name | 128 characters | |
| Things or changes per message | 1,000 | Snapshots and subscriptions arrive in parts |
| Snapshot parts | 10,000 | 10 million Things at most |
| Search results | 1 to 200 | |
| Things per list response | 1 to 1,000 | Lists page with an opaque cursor of up to 128 characters |
| Query, context line, detail, error message | 512 characters | |
| Kinds per provider | 256 in a hello result | |
| Providers in a listing | 64 provider ids, 16 sessions each | The 16 waits on the concurrent session bound (WE5) |
| Process id | 0 to 4,294,967,295 | Both platforms' process ids fit |
| Screen coordinates | plus or minus 1,000,000 points | |
| Request ids, epochs, sequence numbers, window numbers | 0 to 9,007,199,254,740,991 | The largest integer every JSON reader holds exactly |

### Findings

- `typify` 0.10.2 does not enforce `maxItems` (its source says "TODO enforce
  size limitations"), and turns an integer `maximum` into the nearest Rust
  type rather than checking it: a maximum of 200 became an unchecked
  `NonZeroU64`. The generator substitutes `BoundedVec` and `BoundedInteger`,
  with limits read from the schema, for every array and integer definition,
  and the schema rules require each to be a definition so the substitution
  always applies.
- `typify` names a nested object after its parent and property, and gave all
  eight inline `params` objects the one name `RequestParams`: every request
  decoded with the `things.list` parameters. The generated code compiled, so
  only reading it showed this. The schema rules now require every nested
  object and choice to be a named definition, and the committed schema's
  params are named definitions.
- `typify` writes code that clippy's pedantic set rejects in two ways it
  cannot be configured out of: a formatter named `f`, and enums whose
  variants differ greatly in size. Those two lints are allowed on the
  generated module only, with the reason beside the allowance. A `minLength`
  of 0 produced comparisons that are always true, so the schema leaves
  `minLength` out where it would be 0.
- Generated types holding a bounded value do not derive `PartialEq`, because
  `typify` cannot tell the substituted types support it. Tests compare
  messages as JSON values instead.
- serde_json does not check the UTF-8 of text it skips, so the codec checks
  the whole line is UTF-8 before reading it.
- A JSON-RPC response does not say which method it answers. Each result
  carries its method's name in a `method` field, which JSON-RPC allows, so a
  response decodes into the generated types on its own.
- Once the method is known, any breach of the schema, in the envelope or the
  params, is reported as `-32602`. The specification asks only that such
  messages are refused.
- The typography check now treats the code part of YAML, TOML and shell lines
  as code, so the end of options marker that passes options to libFuzzer is
  accepted; comments in those files are still checked.
- The generated file is listed both in the drift check and in `.jscpd.json`,
  which `jscpd` reads on its own. The drift check fails unless the two lists
  match, so the second copy cannot drift.

## 12. WE3: registry (12 December 2026)

Built by one development agent and tested by a separate test agent, which
wrote its own suite in `tests/independent/`. Three rounds of findings, each
fixed by the development agent and verified by the test agent:

| Round | Finding | Fix |
|---|---|---|
| 1 | A session at its Thing bound lost Things when a snapshot replaced them, because new Things were refused before absent ones were removed (section 5) | The bound applies to the set the snapshot leaves behind |
| 2 | Restarting a snapshot again and again grew a session without bound (datum 0.10) | A session never holds more than twice its bound; a newcomer during a snapshot first evicts a Thing the snapshot has not reported |
| 2 | Removing a parent and its child in one mutation published the parent's removal first, so a subscriber held a child naming a missing parent | Removals are published deepest first, by the tree before the mutation |
| 3 | An eviction was neither reported nor counted (datum 0.15) | `RefusalCategory::EvictedAtBound`, reported in the outcome and counted |

Two suggestions from round 1 were adopted: within one report a parent is
published before any child that names it, and a window title alone never
associates two Things, because titles such as Untitled repeat across
applications; a window number or bounds must agree.

### Findings

- The id encoding is length prefixed and unescaped. Under the accepted bounds
  the longest Thing id is 407 characters, inside the 512 bound, so refusing an
  id that does not fit is unreachable today; a test derives the figure from
  the generated types, so a change to either bound is caught.
- Random string property tests did not catch a naive joined encoding; only a
  targeted property did. Random properties alone are weak evidence of
  injectivity.
- WD7 needs a direction to collapse: the Thing with more children is kept, as
  the browser's window holds its tabs, and a tie is declined, so both stay
  visible. This is a registry decision.
- Aliases are not part of the protocol's Thing, so consumers see them only
  through search.
- The alias bounds were held separately by the registry and search with
  different values. The author accepted one set on 12 December 2026: alias
  names of 1 to 64 characters and at most 32 per Thing, both in the schema as
  `AliasName` and `AliasNameList`; 256 rules and 8 conditions per rule, held
  by the registry because only configuration uses them.
- The Rust generator now emits a type alias for every bounded definition, so a
  bound used by no message still has a name both crates can share.
- Left to WE5: adopting a durable id when its holder ends, the sequence
  exhausted case, the hello's `can_focus`, the session end reason, and a list
  of every refusal category for counting.

## 13. WE4: search (12 December 2026)

Built and tested by separate agents, as WE3. Two rounds of findings:

| Round | Finding | Fix |
|---|---|---|
| 1 | A collapsed generic Thing's aliases and metadata were dropped, so its alias found nothing (section 7, WD7) | Every matchable field of the generic counts for the richer Thing |
| 1 | Two generics collapsed into one richer Thing made results depend on input order | Refused as an ambiguous association |
| 1 | One Thing with too many aliases refused the whole index (WR10) | Aliases arrive as `AliasNameList`; a per Thing fault is reported, never fatal to the index |
| 1 | A single letter closure parameter (datum 0.5) | Renamed |
| 2 | A parent cycle of exactly 65 was refused while the docs said it is cut | The depth check runs first |

### Findings

- `frizbee` 0.13.0 reads past the end of short strings in its NEON prefilter
  on purpose, staying within one page, unless its `safe_read` feature is on.
  The first fuzz run crashed under AddressSanitizer on the input `*`. Rust
  treats the over read as undefined behaviour, so the workspace enables
  `safe_read`. It costs about 10 to 20 percent at the median and nothing
  against the target.
- Experiment 6's best field weighting cannot meet D2 by weights alone; a
  ranking tier, own title matches above parent only matches, guarantees it.
- With case ignored, `frizbee` gives its exact match bonus only when case also
  matches.
- Section 7's Browser tab label cannot be derived from a namespaced kind.
  `KindDeclaration` gained an optional `display_name`, and `RefusalReason`
  gained `invalid_query`, both approved by the author.
- Latency at 5,000 Things in release: median about 0.35 ms, p95 0.9 to 2.7 ms
  over several runs, against 20 ms; the slowest adversarial queries, 16 single
  letter terms, stay under 6 ms. The query grammar fuzz target ran over a
  million inputs without a fault.
- Known limitations, documented in the crate: invisible characters in queries,
  context lines cut by character rather than grapheme, direction characters
  passed through, and no Unicode normalisation.

### Dependency record update (datum 0.13): `frizbee`

`frizbee` =0.13.0 now with the `safe_read` feature, which adds no crate. The
fuzz crate enables the same feature.

## 14. Spike S1: one Rust panel (12 December 2026)

A throwaway summon panel was built in egui 0.38 and Slint 1.19, each with
AccessKit, outside the repository. Both behaved as a summon panel on macOS:
the frontmost application stayed frontmost while the panel took keys, the
panel showed above a full screen application, and focus returned on dismissal.
Each needed about 70 lines of objc2 that re-classes winit's window as an
`NSPanel` at run time. Rows reached VoiceOver as static text rather than table
rows, and Slint cannot express the combobox pattern. The binaries were 9.7 and
12.3 MB against 73 KB for a minimal AppKit panel, with about twice the memory.
The author kept native panels (WD3, WD17; specification revision 16).

## 15. WE9 panel core (12 December 2026)

The summon trigger's configuration text is `double SIDE-FAMILY`, for example
`double right-command`, or a chord of one or more modifier families without a
side and one key joined by `+`, for example `option+space`. It is case
insensitive in ASCII only, at most 64 UTF-8 bytes (accepted by the author), and
allows no white space but the plain space. Key names follow the ANSI US layout
and are listed with their macOS virtual key codes in `ChordKey.swift`, checked
against the macOS 27.2 SDK's `kVK_` constants. The double tap interval is
configurable from 100 to 1000 milliseconds, default 350 (accepted by the
author); it bounds press to press and each hold, and the summon fires on the
second release. A chord whose only modifier is Shift on a character key is
refused (accepted by the author). The macOS clash table has seven entries, each
with its source. The detector reads every event's modifier flags, so a held or
lost modifier cannot cause a false summon or leave it deaf.

Independent testing found four breaches of the datum: a Kelvin sign read as
the letter k, an unrecorded bound, a refusal without a category, and
explanations restating the grammar. All were fixed and verified.

## 16. Spike S2: a panel drawn into a pixel buffer (12 December 2026)

A pure Rust renderer drew the Thyme styled panel into a premultiplied BGRA
buffer, presented as layer contents of a non activating NSPanel, as Thyme
presents its frames. Release binary 0.98 MB (egui 9.71 MB, Slint 12.29 MB,
AppKit 73 KB); warm start about 125 ms; idle 0% CPU and 31 MB, or 12 MB with
buffers released on hide; 4.3 ms median and 5.9 ms p99 from keystroke to
screen, of which 0.7 ms is drawing; clean build 7.2 s. Golden image tests of
whole frames work on any host and caught a planted colour change. Against it:
without shaping, bidirectional layout and font fallback, CJK, emoji and Arabic
titles draw as boxes, and adding them brings back the platform text stacks or
tens of megabytes of fonts; text selection, paste and mouse input are lost
unless built; accessibility took 126 lines on macOS with 150 to 250 more
estimated, and 400 to 700 for UI Automation on Windows. It would also need a
change to section 13's native components rule. Recommendation: keep native
panels; the pure renderer pattern may still serve theme previews.

## 17. Swift protocol types and codec strictness (T3, T16; 12 December 2026)

`tfii-swift-codegen` generates strict Swift Codable types from the schema,
reusing the schema rules of `tfii-rust-codegen`, and the drift check covers
`Generated.swift`. Independent parity testing between the two codecs found
the Rust codec too lenient, so both now apply one rule: every decoded message
must re-encode to the line it came from, compared as a JSON value, and a
mismatch is refused with -32602, keeping the request id. This refuses unknown
keys beside a unit alternative's tag and in Focusability, an integer tag, a
list read as EmptyParams, an error response with no id, and null for any
absent optional field. Null is allowed only as the id of an error response; a
request with a null id is refused with -32600, answered with the null id, and
is not a notification. Integers are written plainly, with no fraction,
exponent or -0 (-32602). Swift adds a strict lexical pass before decoding,
refusing as -32700 a byte order mark, any encoding but UTF-8, trailing commas,
invalid escapes and leading zeros, with nesting bounded at 512 levels.

Across 8,250 lines both codecs give the same verdict, code, id and
notification flag, except for nesting deeper than either codec's limit, which
both refuse with different codes; that difference is recorded in
`shared/protocol/README.md`. The round trip roughly triples decode time on a
4 MiB line, to about 30 ms for a dense one; accepted, since the 4 MiB limit
bounds it.

## 18. Experiment 16: Firefox tabs through the Accessibility API (12 December 2026)

Run on the author's Mac, macOS 27.2.1, with the author's Firefox, from the
experiment kit's provider probe as its own launchd job, granted Accessibility
only (WD22). The probe walks each window's tree and stops at every web area,
so page content is never read.

- **Windows:** every Firefox window on the current Space is listed, including
  a private window and a minimised one, which Firefox reports with the subrole
  AXDialog. A full screen window, on its own Space, is not listed at all,
  though the window list shows it; the Accessibility API gives no way to reach
  it without private interfaces. This is the first coverage gap.
- **Tabs:** each window has one AXTabGroup at depth 3, holding every tab as an
  AXRadioButton with subrole AXTabButton at depth 4, including tabs scrolled
  out of the strip. Each gives its full title, whether it is selected (AXValue
  0 or 1), and the actions AXPress, AXShowMenu and AXScrollToVisible. A walk
  visits 40 to 100 nodes per window and takes 6 to 40 ms; 101 tabs in one
  window took 9 ms.
- **URLs:** none are exposed on the tabs. The address field (an AXComboBox
  described as "Search with Google or enter address") holds only the active
  tab's address, and only while the user is not typing into it.
- **Private windows:** told apart only by the window title, which ends with
  Private Browsing after a dash. Nothing on the window or its tabs marks them otherwise,
  so detection depends on Firefox's language and version.
- **Notifications,** watched for 90 seconds while the author opened, navigated,
  dragged, switched and closed tabs: tab switches arrive as
  AXSelectedChildrenChanged on the tab group; additions and closures only
  indirectly, as a selection change or an AXUIElementDestroyed whose element
  can no longer be read; a tab's title change arrived twice; a drag gave
  nothing specific. Subscribing on the application element also delivers
  notifications from page content (links, headings, static text), so a
  provider must subscribe on the tab groups only, and re-read a window's strip
  when it signals, with a slow poll as the fallback.
- **Focus:** pressing a background tab (AXPress) selected it, and raising its
  window brought Firefox to the front with that tab showing.
- **Cost:** with 167 tabs in 11 windows, a full read of every window took a
  median of 81 ms (worst 150 ms). Reading every second for 28 seconds changed
  Firefox's total CPU use by less than the noise between idle runs (52 to 62%
  of one core across 42 processes) and its memory by less than the noise of
  tabs loading. Firefox's accessibility service may already have been active
  from earlier reads, so the cost of first switching it on was not measured.
- **Not covered:** a window on another Space that is not full screen, and
  pressing a tab in a minimised window.

So on the Mac the source finds every tab on the current Space and minimised
windows cheaply, focuses reliably, but misses full screen and other Space
windows, carries no URLs, and detects private windows only by a localised
title. WD22 stays open until experiment 17 on the Windows machine.
WD22 was decided on 13 December 2026 (specification revision 26).

## 19. Tray icon renderer (T19; 12 December 2026)

`tfii-tray-icon` draws the tray icon at run time: an interrobang on a rounded
tile, with a corner radius of 0.22 of the size and an outline of a sixteenth,
at least one pixel, as Thyme's and Punchline's tiles are. The output is a top
down, premultiplied BGRA buffer for sizes 8 to 256; any other size is refused,
never clamped. The buffer fits CGImage with premultiplied first alpha on
macOS, and the DIB Thyme passes to CreateIconIndirect on Windows.

The glyph is drawn from shapes by 4×4 supersampled coverage, with its bar, dot
and stroke on whole pixels, and a curved hook with an open left end and a neck
turning back into the bar. The hook stops at the bar's end, so at every size
from 8 to 256 the dot stands apart below a clear row. The interrobang's shape
was approved by the author on 12 December 2026, from the 8x review sheet.

Muted keeps three eighths of each colour's distance from the panel fill, per
channel. Where that would raise the WCAG contrast against the tile, which can
happen when a colour is lighter than its tile in some channels and darker in
others, the share drops to two, one and then zero eighths, and the first share
whose contrast is strictly below the active contrast is used. At every share a
channel that differs from the tile's keeps at least one step, so the muted
glyph never matches its tile. If no share lowers the contrast, the colour is
kept. Thyme mutes from 7.48 to 2.23; System as macOS 27.2.1 resolves it, light
15.07 to 3.01 and dark 12.36 to 3.08. With the System theme, macOS uses an
alpha only template mask, muted to three eighths opacity.

Golden images are kept at 16, 18, 22, 32 and 44 pixels, with a tolerance of 1
per channel. `tfii-drawn-panel-ffi` exposes the icon through a C ABI with
statuses, refusing a null destination, a size out of range, a length above
`isize::MAX` or not exactly the icon's, and an unknown state or colour, before
any slice is formed. Its header is checked against the library's own
declarations. Both crates build optimised in development, which brings their
tests from about 76 s to 7 s. `png` 0.18.1 is a development dependency only,
with the record kept in T19's tracker entry.

Open: the share choice compares contrasts computed with `powf`, so a different
maths library could in principle choose another share where two contrasts
differ by one rounding step. Thyme and System are far from such ties; a table
of the 256 linear channel values would remove the risk, and is to be checked
when the Windows panel (T12) renders the icon.

## 20. WE5: the daemon's transport, the client library and the contract suite (T5; 12 December 2026)

`tfiid-ipc` serves the protocol over a Unix domain socket at
`~/Library/Application Support/tfii/socket/tfiid.sock`, in a directory of mode
0700 owned by the user, refusing any peer whose user id differs. The daemon
holds an exclusive lock on `tfiid.lock` in that directory for its lifetime and
binds or replaces the socket only while holding it, so a second daemon fails
loudly with `daemon_already_listening`. `tfii-client` is the Rust client, and
`tfii-provider-contract` is the suite every provider must pass, now with 13
checks. tokio 1.54.1 is the one new dependency, recorded in section 7, area 5.
Windows' named pipe waits on experiment 11 and refuses loudly until then.

Bounds are by items and by bytes, and each is a named value awaiting the
author's acceptance with the transport contract (C4): 8 sessions per provider,
5,000 Things per session and 7,500 in all, 16 MiB of Things per session and
64 MiB in all, 64 connections with 8 kept for providers, a 2 s focus timeout,
5 s hello and write timeouts, 10 s to finish a line once begun, subscriber
queues of 1,024 events or 4 MiB, 16 outstanding focus requests per session,
and an event log queue of 4,096 lines. Things are accounted incrementally:
each Thing a report touched is recounted from the version the registry kept,
a replacing snapshot is measured without the Things it replaces, and byte
budgets apply on every admission; a one Thing batch costs about 13 µs against
7,501 Things. A change to a Thing a session never reported is refused.

Listing cursors carry the registry generation, so a forged or stale cursor is
refused. The event log is written off the state lock through a bounded queue,
and dropped lines are counted, so a blocked standard error cannot stall the
daemon. Start lines are structured JSON and carry no paths; an operating
system error gives only its kind. Five rounds of independent testing, with
property tests that check the accounts against a recount after every step,
found and closed 3 transport findings, 8 suggestions, and 6 accounting
findings.

Found in passing: search latency rises from about p99 1.5 ms to 5.6 ms while a
provider sends 100 changes a second, because the search index is rebuilt on
every change; a follow-up for WE4.

## 21. One rule for showing provider text (F1; 14 December 2026)

`tfii-displayable-text` is a pure crate with no dependencies holding the one
rule by which provider supplied text is shown: the command line's human
output and the escapes of its machine output (section 12), the panels' rows
and tray menu (section 13), and the macOS provider's blank title test
(section 9). Before it, the command line, the provider and the panel each had
a set of their own, and the command line's let the soft hyphen, U+180E,
U+206A to U+206F, U+FFF9 to U+FFFB and tag characters through, while all
three removed the joiners and so split joined emoji.

- Always removed: control characters, and every default ignorable code point
  of Unicode 17 except the joiners and variation selectors, plus the line and
  paragraph separators, the interlinear annotation characters and the
  Egyptian hieroglyph format controls. The visible prefixed number marks
  (U+0600 to U+0605 and the like) and the Braille blank U+2800 are kept.
- Joiners (U+200C, U+200D) are kept only between two visible characters that
  are not ASCII, judged once the always removed are gone and looking past a
  selector on the character before. A joiner at either end, beside white
  space or ASCII, or before another joiner or a selector is removed, so a run
  keeps only its last. Family emoji and Persian and Indic words survive; the
  residual risk is that a kept joiner is invisible, so two titles may look
  alike, but it can neither reorder nor hide text.
- Variation selectors (U+180B to U+180D, U+180F, U+FE00 to U+FE0F, U+E0100 to
  U+E01EF) are kept only directly after a character they apply to, and only
  one: U+FE0E and U+FE0F after an emoji, U+FE0F also after a keycap base
  (`#`, `*`, `0` to `9`) when U+20E3 follows it, U+FE00 to U+FE0D after an
  ideograph or a visible character (no mark, space or unassigned code point)
  of Myanmar and its extensions, the mathematical operators and their
  supplement, Phags-pa or Manichaean, the ideographic variation selectors
  after an ideograph, and the Mongolian free variation selectors after a
  Mongolian letter. None survives after another ASCII character, the
  Braille blank, white space, a tag or a character that draws nothing (finding 1 of F1's first test round:
  one selector per visible character had carried a byte per character). The
  residual: the one selector kept can still be chosen, so an emoji carries a
  bit, a character of a standardized block one of fourteen values, and an
  ideograph about a byte. The emoji, ideographic and Mongolian bases were
  generated from Swift 6.4.2's `Unicode.Scalar.Properties` (`isEmoji`
  without ASCII, skin tone modifiers and regional indicators;
  `isIdeographic`; Mongolian Lo), Unicode 17.0, by a one time script whose
  predicates the panel test `testTheGeneratedBaseTablesMatchSwiftsUnicodeProperties`
  holds and checks on every run. No Unicode data file is vendored: the exact
  lists (`emoji-variation-sequences.txt`, `StandardizedVariants.txt`, the
  Ideographic Variation Database) would narrow the residual to registered
  sequences, and need the author's approval to download and vendor.
- Letters and symbols that draw nothing but are characters in their own
  right (the Egyptian hieroglyph full and half blanks, the musical null
  notehead) are kept, but a title of only them and white space is blank, no
  selector applies to them and no joiner joins them. The Hangul fillers,
  default ignorable and used to make names look blank, and the Khitan small
  script filler, a mark with the `Ideographic` property that would otherwise
  take a selector behind nothing, are removed; theme visible text now
  refuses the Khitan filler too, in `ThemeText` and the schema pattern, so a
  theme name still never holds what a title cannot show. A panel test checks
  that no selector base is blank, removed, a mark, a format character, a
  space, private use or unassigned. Joiners still join marks, since an Indic
  half form needs a joiner after the virama; with no category data in Rust,
  a joiner between two unassigned or private use characters is kept, one at
  most per gap.
- Subdivision flags: only England, Scotland and Wales, the three Unicode
  recommends for general interchange, keep their tags, and only as the exact
  sequence after U+1F3F4. Any other tag sequence leaves the black flag alone.
  Keeping every well formed sequence would let any lower case letters and
  digits ride hidden behind a black flag; removing all tags would show those
  three flags as black flags.

The panel's Swift `ProviderText` calls the crate's rule through
`tfii_displayable_text` in `tfii-drawn-panel-ffi` (T29), and its tests run the
crate's `testdata/displayable-cases.json`, as the crate and the provider do. The
theme format's visible text stays its own list: it refuses rather than
strips, belongs to the theme format and its schema pattern, and refuses
every character this rule may remove, which a panel test checks.
