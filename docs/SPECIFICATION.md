# The fuck is it? Specification

Short name: tfii, which is also the executable name
Platform: macOS and Windows (Windows from revision 13)
Implementation language: Rust for the core, with other languages where a product requires them (section 3)
Status: Draft
Applies: Engineering datum version 2, 20 September 2026
Optional modules applied: Module B. Several products implement one contract (the tfii protocol) and share code: the daemon, the macOS window provider, the command line interface, the search panel, and the browser bridge. Module A is not applied, because Rust is memory safe; the project instead confines `unsafe` to the platform crates and forbids it everywhere else (section 3).
Implementation log: `IMPLEMENTATION_LOG.md`
Deviation records: `IMPLEMENTATION_DEVIATIONS.md`, one per product directory and one under `shared/`
Identifiers: rules WR1 to WR15, phases WE1 to WE15, decisions WD1 to WD22, findings WF1 onward

**The fuck is it? finds things that are already open. It does not open new things.**

## Revision record

Provisional, so revised in place, with each change recorded (datum 0.11).

| Revision | Date | Change | Reason |
|---|---|---|---|
| 1 | 4 December 2026 | First complete specification, written against the datum | Author request |
| 2 | 4 December 2026 | Named The fuck is it?, short name and executable `tfii` | The earlier working name's executable, `where`, collides with a zsh builtin (WF2); the author chose the new name |
| 2 | 4 December 2026 | No Screen Recording, Input Monitoring or Full Disk Access, as a settled rule (WR15) | Author decision |
| 2 | 4 December 2026 | Signing reuses The Front Buttons' identity (WD12) | Author decision |
| 3 | 4 December 2026 | Made self contained: every part of the author's original draft is incorporated, and nothing refers back to it | Author request |
| 4 | 4 December 2026 | The panel is summoned by a double tap of a configured key, Escape by default, replacing a shortcut chord (section 13, WD9) | Author decision |
| 4 | 4 December 2026 | Licence MIT (WD13) | Author decision |
| 5 | 4 December 2026 | The summon key is a modifier, Right Option by default, replacing Escape (section 13, WD9) | Escape reaches the frontmost application and clashes with it; a modifier pressed alone does nothing there. Author decision |
| 6 | 4 December 2026 | Recording an omission: revision 4 also changed section 22 to list the panel as a second holder of Accessibility, and that change was not logged at the time | Author review |
| 6 | 4 December 2026 | The claim that a global event monitor needs only Accessibility is now an assumption to verify, not a stated fact, with a stop if it proves false (section 13, WD9, Appendix A) | Author review: the source documentation had not been read |
| 6 | 4 December 2026 | Built in providers become their own executables with their own identifiers, and section 22 states the least privilege requirement rather than a fixed list of holders, both settled by WD2 after experiments 3 and 4 (sections 5, 15, 22, WD2) | Author review: WD2 and section 22 contradicted each other |
| 7 | 4 December 2026 | The window provider becomes its own product, depending only on `shared`; the unsafe allowlist names it (section 3) | Author review: the layout still assumed the provider ran from the daemon's binary |
| 7 | 4 December 2026 | Supervision, restart tests and restart counting depend on the WD2 option (WE5, section 21); WE10 manages one LaunchAgent per owned provider under WD2 (b); WD2 also blocks WE10 | Author review: these still assumed WD2 (a) |
| 7 | 4 December 2026 | Providers whose lifecycle belongs to another application, such as the native host, are never supervised by tfii (section 15) | Author review: section 15 implied tfii keeps the native host running, which predates revision 6 |
| 7 | 4 December 2026 | WE7 also waits on experiment 4 and WD2 | Author review: WD2 depends on experiments 3 and 4, and WE7 depends on WD2 |
| 8 | 4 December 2026 | One provider id may hold several concurrent sessions; sessions, Thing ownership and removal are keyed on the session; epochs are unique across all sessions; duplicate durable ids across sessions are refused; hello carries an instance label; sessions per provider id are bounded (sections 4, 5, 11, 12, 21, WD6, WE3, WE5) | Author review: each browser starts its own native host, so a second browser would have looked like a reconnect and wiped the first browser's tabs. Predates revision 7 |
| 8 | 4 December 2026 | Owned providers come from a table built into the daemon, which also marks single instance providers, never from a provider's hello (section 15, WE5) | Author review: trusting a provider to declare itself owned would trust the provider |
| 8 | 4 December 2026 | WE10 also waits on experiment 3 | Author review: WD2 blocks WE10 |
| 9 | 10 December 2026 | Swift protocol types come from a small generator of the project's own under `shared/` (section 3, WD5 resolved) | Plan finding WF9: no existing Swift generator keeps the schema's strictness. Author decision D1 |
| 9 | 10 December 2026 | Search also matches the titles of a Thing's parents, at the lowest weight; WE4's StopBath test states explicit constraints instead of an exact order (section 7, WE4) | Plan finding WF11: the table's `SPEC.md` row matches only through its parent, and no weighting of the earlier fields gives the order as written. Author decision D2 |
| 9 | 10 December 2026 | The fuzzy matcher is `frizbee` (WD8 resolved) | Plan reading and experiment 6. Author decision D4 |
| 9 | 10 December 2026 | WE1 adds one CI job on a pinned nightly toolchain for Miri and a short fuzz run | Datum 0.10 analysis and fuzzing need nightly in Rust. Author decision D5 |
| 9 | 10 December 2026 | Executable identifiers named (WD12) | Author decision D6 |
| 9 | 10 December 2026 | Findings WF7 to WF11 added from the Plan record | Plan stage, 10 December 2026 |
| 10 | 10 December 2026 | WD2 resolved as option (b): the window provider runs under its own LaunchAgent, and the daemon supervises nothing; the WD2 (a) branches are removed from sections 3, 15 and 21, WE5 and WE10 | Experiment 3: a provider launched by the daemon had its Accessibility request attributed to the daemon, so option (a) puts the daemon in the grant, which WD2's own rule excludes; launched by its own job, the provider held the grant alone |
| 10 | 10 December 2026 | Grants are keyed to identifier and signing certificate, and survive rebuilds (WD12, WF7 resolved) | Experiments 3 and 4 |
| 10 | 10 December 2026 | The summon monitor's Accessibility only expectation is verified; the default double tap interval is 350 milliseconds; Secure Keyboard Entry does not stop the summon; WD9 no longer subject to Appendix A (section 13, WD9, WF6 resolved) | Experiment 7 |
| 10 | 10 December 2026 | The window provider coalesces title changes, filters windows that are not standard, and raises across Spaces and full screen as observed (section 9, WF8 resolved) | Experiments 1 and 2 |
| 10 | 10 December 2026 | The panel is installed in an Applications folder; the installer and troubleshooting documents cover grants listed by path, stale grants and manual removal (sections 15 and 22, WE10) | Plan findings WF14 and WF15 |
| 10 | 10 December 2026 | Findings WF12 to WF16 added; WF13 and WF16 await the author before WE9 | Plan stage, 10 December 2026 |
| 11 | 10 December 2026 | The default summon key is Right Command, replacing Right Option (section 13, WD9, WE9, WF13 resolved) | The clash table for the author's applications: Claude desktop binds double Option, and the author's JetBrains IDEs bind double Shift and double Control; nothing on the author's Mac binds double Command. Author decision |
| 11 | 10 December 2026 | The summon trigger is configurable as a double tap of any one modifier or as a key chord, the chord registered as a system hot key; the clash table warns rather than refuses (sections 13 and 15, WD9, WE9, experiment 8, Appendix A) | Author request: users must be able to make the summon work for their own setup |
| 12 | 10 December 2026 | The section 3 diagram is drawn with box drawing characters, and the closing rule is removed (WF12 resolved) | Datum 0.8: runs of hyphens outside table separators and flags. Author request |
| 12 | 10 December 2026 | WF16 accepted as a documented limitation (section 13) | Author decision |
| 12 | 10 December 2026 | Key chords verified to need no permission; a chord already bound elsewhere fires both, and registration does not report it, so the clash table carries known chords too (section 13, Appendix A) | Experiment 8 |
| 13 | 10 December 2026 | Windows joins this delivery: a Windows window provider, a Windows panel and Windows packaging (sections 3, 9, 11, 13, 15, 22, WE11 to WE13); the core, protocol, CLI and browser bridge serve both platforms | Author request: tfii must work on Windows too |
| 13 | 10 December 2026 | Windows decisions WD15 to WD19 opened, Windows Plan reading and experiments 9 to 14 added, findings WF17 to WF20 added, and Appendix A rows added; each blocks only the Windows phases | Windows has not been read or tried; the author's Windows machine is where the experiments run |
| 13 | 10 December 2026 | Experiment 5's Chrome and Edge parts move to the Windows machine as experiment 14; WE1 runs CI on macOS and Windows runners | Author decision: Chrome and Edge are installed only on the author's Windows machine |
| 14 | 10 December 2026 | The TypeScript project, its strict mode and its lint move from WE1 to WE8 (WE1, WE8) | No TypeScript exists before the extension, so the project would check nothing until then. Author decision |
| 26 | 13 December 2026 | WD22 decided: the extension bridge is the only browser tab source, on both platforms, and the accessibility tab source is not built, kept as a fallback to reconsider only if experiment 14 shows the extension or its native host refused on the Windows machine. WD20 decided: the Windows executables ship unsigned for now, revisited after experiments 9 to 13. WD18 decided: the Windows default trigger is a key chord, and the double tap, which needs a low level keyboard hook, is an opt in, offered once experiment 12 has shown it works on the machine. Experiments 15 and 17 marked as run (sections 10, 13 and 17, WE8, WE12, WE13, Appendix A) | Experiments 15 and 17, run on the author's Windows machine; results held privately. Author decisions |
| 25 | 13 December 2026 | The System theme draws a platform colour that falls short of the contrast rule stronger, by the least change that meets it, and follows increased contrast; an accent that cannot meet the rule in any shade gives way to an inverted selection (section 13, WE9, WE12) | The macOS panel found the platform's outline, divider, dim text and accent below AA (DP3). Author decision: stronger colours rather than an exception |
| 24 | 13 December 2026 | A titled window that reports itself minimised is published whatever its subrole, so a minimised Firefox window, which reports AXDialog, stays in search; untitled windows and dialogs that are not minimised are still withheld (section 9, WE7) | Experiment 16 and the window provider's testing: withholding it dropped a window from search while minimised and left experiment 2's restore case unfindable. Author decision |
| 23 | 13 December 2026 | The Thing and protocol contracts are frozen: the schema, and every macOS value in `shared/protocol/TRANSPORT.md`, including the socket path, every transport and session bound, the operations each role is offered, the cursor and identity rules, and the logged event names; the daemon never sends a goodbye, and a hello declaring a kind twice is answered `-32602` with no refusal reason. The Windows transport stays open on WD15 and experiment 11 (sections 4 and 11, WE5, Appendix A) | Author decision: every proposed value accepted as built |
| 22 | 12 December 2026 | The command line's exit codes gain failure (1) and usage (2), fixing the full set at eight, and a change subscription takes an optional filter query that the daemon applies, so `tfii watch` can filter without the client parsing queries (sections 6, 11 and 12, WE5, WE6) | The command line work found no code for a bad command line or an unexpected failure, and that the protocol's subscription could not carry the watch filter. Author decisions |
| 21 | 12 December 2026 | An accessibility tab source is evaluated beside the extension bridge: experiments 16 and 17 read each browser's tab strip through the Accessibility API and UI Automation, which tfii already has or needs no permission for, and decision WD22 chooses the extension, the accessibility source, or both. On Windows, Edge is the browser in daily use and comes first; Chrome and Firefox are used occasionally (section 10, WE8, experiments 14, 16 and 17) | The author asked for a way to find tabs without further permissions; a managed work machine may also refuse the extension. Author statement on Windows browsers |
| 20 | 12 December 2026 | Each panel app answers the link `tfii://summon`, which summons the panel as the trigger does, and the command line gains `tfii summon`, which opens that link, so a macro pad such as The Front Buttons, a script or a shortcut can summon the panel (sections 12 and 13, WE6, WE9, WE12) | The author wants a key on The Front Buttons that opens the panel. Author decision |
| 19 | 12 December 2026 | Each panel app shows a tray icon (the menu bar on macOS, the notification area on Windows): an interrobang drawn at run time in the theme's colours on a dark rounded tile, as Thyme and Punchline draw theirs, with a menu for searching, status, panel style, theme, login start and quitting (section 13, WE9, WE12) | The author asked for a tray icon matching Thyme and Punchline; it also gives the panel a discoverable, keyboard reachable way in besides the trigger. Author decision |
| 18 | 12 December 2026 | A second, drawn panel joins the native one on both platforms as an opt in experiment: one shared pure Rust renderer draws the Thyme styled panel into a pixel buffer, as Thyme draws its clock, and a thin presenter in each panel app shows it. Native stays the default; the losing style is retired after a review (sections 3 and 13, WD21, WE14, WE15) | Spike S2 (Plan record): the drawn panel was fast and small (about 1 MB, 4.3 ms per keystroke, 0% idle CPU) and testable with golden images, but needs text shaping, font fallback, input and accessibility built by hand. The author wants to compare the two styles in daily use on both platforms before keeping one. Author decision |
| 17 | 12 December 2026 | A clash warning is shown once, when the trigger is first set or changed, not on every start; the double tap interval is configurable from 100 to 1000 milliseconds; trigger text is at most 64 bytes, and a Shift only chord on a character key is refused (section 13, WE9) | The default trigger matches the clash table's optional Siri double Command entry, so every start would warn even with that shortcut off. Author decision |
| 16 | 12 December 2026 | Native panels kept on both platforms (WD3 reaffirmed, WD17 resolved); the panel's look follows the author's Thyme scheme as the default theme, and users may choose or write themes, defined once in a shared theme format (sections 13 and 15, WE9, WE12) | Spike S1 (Plan record): one Rust panel in egui or Slint behaved correctly but needed platform code anyway, fell short of native VoiceOver support, and cost 130 to 170 times the binary size. Author decisions |
| 15 | 12 December 2026 | The Windows target is the author's managed work machine: finding WF21, decision WD20 (Windows code signing), experiment 15 on the machine's policies, WD18's recommendation leans to a chord, and Appendix A rows added (WD18, WD20, WE8, WE12, WE13) | Author statement: tfii is to run on the author's work Windows machine |

Identifier prefixes are W, from the product's original working name, because T is already used by The Front Buttons' specification.

## Scope of this specification

This specification is complete. It defines the product, its principles, every contract, the first set of providers and consumers, and every phase needed to deliver them.

Further providers, and platforms other than macOS and Windows, are listed in section 20. Each joins through the provider contract defined here, so each needs its own phase plan when its time comes, but no change to this specification's contracts.

## What this specification is not

Read on 4 December 2026:

- the author's original draft of this product, whose content is wholly incorporated here
- the engineering datum, version 2
- Apple developer forum threads on window title access, which say that `kCGWindowName` is only populated for a process with the Screen Recording privilege

Not read:

- Apple documentation for the Accessibility API, `NSRunningApplication`, `NSWorkspace`, `NSPanel` or global event monitors
- the Chrome, Firefox and Safari native messaging and extension documentation
- any Rust crate (for Objective-C bridging, fuzzy matching, serialisation or schema generation)
- the JetBrains plugin API
- Terminal or iTerm2 scripting
- the reference implementations named in the datum

Every claim about those is a Plan stage question, and the ones the design leans on are in Appendix A.

## What the subject requires beyond the datum

- **The registry holds sensitive metadata:** window titles, document names, tab titles and URLs. It is held in memory only, never written to disk, and never logged.
- **Platform permissions are part of the design.** Every permission requested, on macOS or Windows, is named, justified and observable when missing.
- **The daemon runs continuously in the background,** so idle cost is a requirement, not a nicety.
- **Provider and consumer processes are untrusted** with respect to the registry. They run as the same user, but they could be any program that user runs.

## 1. Overview

The fuck is it? is a local system utility for discovering, searching and focusing things that are already open on a computer.

Desktop environments are good at finding installed applications and files, and poor at finding the things a user is actively working with. An open browser tab, an IDE project, an editor tab, a terminal session and an open document are each meaningful on their own, but reaching one usually means going through its owning application first.

tfii keeps a unified, searchable registry of these open things. The user can locate and focus any of them without knowing which application, window or workspace holds it.

## 2. Principles

Settled by the author.

| ID | Rule |
|---|---|
| WR1 | **MUST NOT:** launch applications, open files or create tabs, including as a fallback when a search finds nothing. Discovery, not creation. |
| WR2 | **MUST:** treat an application window as one kind of Thing, not as the unit of discovery. Things, not applications. |
| WR3 | **MUST:** index, search and communicate locally. **MUST NOT:** require accounts, cloud services or external infrastructure. **MUST NOT:** open any network facing listener. |
| WR4 | **MUST:** support new kinds of Thing without modifying the core registry. Extensible by contract. |
| WR5 | **MUST:** offer every operation through the documented protocol. The panel is never the only way in. |
| WR6 | **MUST:** be suitable for continuous background operation (targets in Appendix A). |
| WR7 | **MUST NOT:** change a discovered Thing beyond what focusing it requires. |
| WR8 | **MUST:** represent only currently available Things. **MUST NOT:** keep a history of user activity. Ephemeral by default. |
| WR9 | **MUST:** remove unavailable Things from the active registry. A Thing's provider, not the registry, establishes whether it exists. |
| WR10 | **MUST:** keep working when any single provider fails or is absent. |
| WR11 | **MUST:** report failure when a Thing cannot be focused, and never substitute a replacement. |
| WR12 | **MUST:** keep the registry, search and protocol free of platform APIs, user interfaces and application specific code. |
| WR13 | **MUST NOT:** let an identifier silently resolve to an unrelated Thing. |
| WR14 | **MUST NOT:** become an application launcher, filesystem search engine, window manager, browser history search, clipboard manager, workspace restorer, general purpose automation engine, productivity monitor, cloud synchronised service, or Spotlight replacement. No added feature may compromise discovering and focusing existing Things. |
| WR15 | **MUST NOT:** request Screen Recording, Input Monitoring or Full Disk Access, in any phase. The author has ruled these out as beyond what the project can carry. A feature that would need one is redesigned or dropped. |

## 3. Architecture

```text
                  Consumers

     Search panel    CLI    External applications
          │           │              │
          └───────────┼──────────────┘
                      │
            Local protocol (socket)
                      │
               Thing registry
              Search and focus
                      │
          ┌───────────┼──────────────┐
          │           │              │
        Window      Browser        Other
      providers      bridge       providers
```

The core is Rust. That gives direct access to macOS and Windows platform APIs, predictable memory use without a garbage collector, and a small footprint for a service that never stops. Platform code stays out of the registry, search and protocol (WR12). Each platform's panel uses that platform's native components, not an embedded browser or web framework. Each panel app can instead show the drawn panel, an opt in experiment drawn by one shared pure Rust renderer into a pixel buffer (section 13, WD21).

### Products and repository

```
shared/protocol/                 the protocol schema: the single source of every message and type
shared/rust/tfii-protocol/       Rust types generated from the schema, plus the bounded codec
shared/rust/tfii-client/         the Rust client library: connect, hello, call, subscribe
shared/rust/tfii-swift-codegen/  the generator of strict Swift Codable types from the schema (WD5)
shared/rust/tfii-drawn-panel/    the drawn panel's pure renderer and model: theme, layout, text and pixels; no platform code (WD21)
shared/rust/tfii-drawn-panel-ffi/ the C ABI over the renderer and the tray icon, linked into both panel apps (WD21)
shared/rust/tfii-tray-icon/      the tray icon drawn into a pixel buffer from the theme; pure
shared/rust/tfii-displayable-text/ the one rule for showing provider text: the invisible characters removed, and the blank title test; pure
shared/theme/                    the theme format and the built in themes, read by every panel
shared/experiments/windows/      the Windows experiment kit for experiments 9 to 13, 15 and 17 (PowerShell, with a C# probe compiled on the machine)
products/tfiid/                  the daemon
  crates/registry/               store, identity, lifecycle, associator, change feed; pure
  crates/search/                 index, matcher, query grammar, ranking, context; pure
  crates/ipc/                    socket server, peer checks, sessions; no supervision (WD2)
  src/                           composition root
products/provider-macos-windows/ the macOS window provider: its own executable, identifier and signing (WD2)
products/provider-win32-windows/ the Windows window provider: its own executable (WD16)
products/tfii-cli/               the command line client
products/tfii-panel/             the macOS search panel (WD3)
products/tfii-panel-windows/     the Windows search panel (WD17)
products/browser-bridge/
  extension/                     one WebExtension for Chromium browsers and Firefox, in TypeScript
  native-host/                   native messaging host in Rust: browser stdio to the daemon socket
```

- **MUST:** the registry and search crates declare `#![forbid(unsafe_code)]` and depend on no platform, user interface or transport crate. A CI check fails if they import one (WE1).
- **MUST:** `unsafe` appears only in an explicit list of platform code. Each block carries a comment explaining why it is sound (datum 0.6). A CI check enforces the list. As designed, the list holds `products/provider-macos-windows`, `products/provider-win32-windows` and `shared/rust/tfii-drawn-panel-ffi` (WD21); any other entry, such as a peer credential call or a pipe security descriptor in `ipc`, is added when first needed with its reason recorded.
- **MUST:** each window provider is its own product, depending only on `shared`: the protocol types, the client library and the provider contract suite. It never depends on the daemon's crates. That gives it its own executable and identifier (WD2, section 22) and keeps the Module B rule that products never depend on each other.
- **MUST:** products depend on `shared` and never on each other (Module B).
- **MUST:** every type that crosses a process boundary, in Rust, Swift (WD3), TypeScript and the Windows panel's language (WD17), is generated from `shared/protocol`. CI regenerates them and fails on any difference. No language writes those types by hand.
- **MUST:** providers and consumers need not share the core's language or link against it. The protocol is their only dependency.

### Ownership (one owner per fact)

| Fact | Owner |
|---|---|
| Message and Thing shapes | `shared/protocol` |
| Which Things exist | Their provider |
| Identity, lifecycle and relationships | `registry` |
| Associations between providers' Things | The associator in `registry` |
| Matching, ranking, filter grammar and context lines | `search` |
| How to focus a Thing | Its provider |
| Presentation | Each consumer, from values the daemon hands it |

Consumers never parse queries, build context lines or rank results. They send the user's text, and the daemon returns ordered results with context already made. The panel, the CLI and any external consumer therefore behave identically, and none of them holds a copy of the search logic.

## 4. The Thing (contract frozen at WE5)

A Thing is an independently discoverable and focusable resource. Examples:

- application windows
- browser windows and tabs
- IDE projects and their editor tabs
- terminal windows, tabs and sessions
- open documents
- Finder windows and tabs
- AI conversation and coding sessions
- anything a third party application registers

The core never needs to understand how a kind of Thing works. The schema is owned by `shared/protocol` and was frozen by the author at WE5 on 13 December 2026 (datum 0.11, revision 23).

### Fields

| Field | Required | Meaning | Bound |
|---|---|---|---|
| `id` | Yes | Opaque identifier (see Identity) | Appendix A |
| `title` | Yes | What the user sees and searches first | Appendix A |
| `kind` | Yes | A namespaced string declared by its provider, such as `macos.window` or `browser.tab`. The core never interprets it | Appendix A |
| `provider` | Yes | The owning provider's id | Appendix A |
| `application` | Yes | Bundle identifier and display name of the owning application | Appendix A |
| `parent` | No | The id of the Thing that contains it | |
| `metadata` | No | Named string values, each marked searchable or not, such as `url` and `path` | Count and length bounds |
| `icon` | No | An application bundle reference, a system symbol name, or a small image | Byte bound |
| `focusable` | Yes | Whether the provider can focus it right now; if not, why | |
| `anchors` | No | Facts that help associate it with Things from other providers: process id, platform window number, window title, bounds | Bounds |

Users never set aliases on Things directly. Aliases are rules in configuration that match Things by kind and metadata (for example, browser tabs whose URL starts with a given prefix get the alias `ci`), and the registry applies them when indexing. That keeps WR8: aliases persist as rules, never as a record of particular Things.

### Identity

- **MUST:** a Thing id is the provider id, the provider instance's epoch, and the provider's local id, joined and opaque to consumers.
- **MUST:** every provider session gets its own epoch, unique among all sessions the daemon has accepted since it started, including concurrent sessions of the same provider id. An id from another epoch resolves to not found, never to a Thing from a different session. This is how WR13 holds for providers that cannot establish continuity, and how concurrent sessions of one provider id never collide.
- **MUST:** a provider declares one continuity level per kind:
  - `session`: the local id is meaningful only while the provider session lives. Window numbers and browser tab ids are examples.
  - `durable`: the provider can re-establish the same Thing across restarts, such as a project path.

  For `durable` kinds, ids omit the epoch, and on every focus the provider confirms identity before acting. A durable id belongs to the live session that reported it first; the same durable id reported by another live session of that provider id is refused and counted, never allowed to overwrite.
- **GUIDANCE:** external consumers that bind to Things over time, such as The Front Buttons, store a durable id where the kind offers one, or an alias name, rather than a session id.

### Relationships and association

A Thing may sit inside another: a browser tab is in a browser window, which belongs to a browser application. Relationships improve search and give context, without the user ever navigating the hierarchy.

- **MUST:** parents form a tree. A Thing whose parent is unknown or has gone is shown without one, never dropped.
- **MUST:** when two providers report the same real world object (the window provider sees a browser window; the browser bridge sees the same window as the container of its tabs), the registry may associate them using anchors. It associates only on an unambiguous match. An ambiguous case stays as two separate Things, because a wrong association would focus the wrong window.
- **MUST:** the association rules live in one registry component, the associator. Providers supply anchors and never decide associations themselves. How associated Things are shown is WD7.

## 5. Providers

A provider discovers, monitors and focuses Things in one domain. It may use operating system APIs, application APIs, browser extensions, application plugins, or anything else supported. It reports what exists; the registry never decides that for it.

| Provider | Things | Integration | Delivery |
|---|---|---|---|
| macOS windows | Application windows | Accessibility API (section 9) | This specification |
| Chromium browsers | Browser windows and tabs | Browser bridge (section 10) | This specification; browsers confirmed in Plan |
| Firefox | Browser windows and tabs | Browser bridge (section 10) | This specification |
| External | Anything a program registers | The provider contract over the protocol | This specification, since the contract is the API |
| Safari | Browser windows and tabs | WD10 | Section 20 |
| JetBrains | Projects, windows and editor tabs | IDE plugin | Section 20 |
| Terminal | Windows, tabs and sessions | Application scripting or integration | Section 20 |
| Finder | Windows and tabs | To be read | Section 20 |
| Neovim | Editor instances and buffers | Neovim's RPC | Section 20 |
| AI sessions | Conversation and coding sessions | Per application | Section 20 |

### Provider contract (frozen at WE5)

- **MUST:** every provider, built in or external, speaks the same protocol over the daemon's socket. The registry knows exactly one kind of provider session. Built in providers run as their own executables, each with its own signing identifier, so each holds only the permissions it needs (WD2, section 22). One session implementation also gives crash isolation (WR10) without a second code path.
- **MUST:** a provider session follows this lifecycle:

| Step | Direction | Content |
|---|---|---|
| Hello | Provider to daemon | Protocol version, provider id, display name, an instance label for this session (such as Chrome or Firefox; display only, bounded and untrusted), kinds offered, each kind's continuity level, capabilities |
| Welcome | Daemon to provider | Accepted version and session epoch, or a refusal with a reason |
| Snapshot | Provider to daemon | Every Thing it currently knows, replacing anything earlier in this session |
| Changes | Provider to daemon | Thing added, changed or removed |
| Status | Provider to daemon | Healthy, or degraded with a reason category (such as a missing permission) |
| Focus | Daemon to provider | A local id |
| Focus result | Provider to daemon | Focused, not found, or failed with a reason category, within a bounded time |
| Goodbye or disconnect | Either | The session ends |

- **MUST:** one provider id may hold several concurrent sessions. Each browser starts its own native host, so Chrome, Edge, Firefox and each extra profile are separate sessions of the same provider id.
- **MUST:** the registry keys sessions, Thing ownership and removal on the session, never on the provider id alone.
- **MUST:** when a session ends for any reason, the registry removes that session's Things at once, and only that session's (WR9). Nothing waits for a reconnect. A reconnecting provider is a new session, with a new epoch and a fresh snapshot.
- **MUST:** concurrent sessions per provider id are bounded (Appendix A), and a session beyond the bound is refused with a reason.
- **MUST:** a provider may send a full snapshot again at any time, and the registry reconciles it, so a provider that loses track of its changes can recover cheaply.
- **MUST:** a provider reports its own failures and limitations through status, never by going quiet.
- **MUST:** one contract test suite in `shared` defines correct provider behaviour from the daemon's side. Every provider runs against a double of the daemon, and the daemon runs against a double of a provider (datum 0.17 item 18: contract tests, not a general end to end suite).

## 6. Registry

The registry is the centre of tfii. It registers and removes Things, updates their metadata, tracks which provider owns each, maintains relationships, serves search, routes focus, and publishes changes. It is not the source of truth for whether a Thing exists: its provider is.

- **MUST:** the registry is an in memory store keyed by Thing id, with child lists, applied alias rules, and a change feed numbered in sequence.
- **MUST:** a subscription starts with a snapshot and then receives changes. A subscriber that disconnects gets a fresh snapshot when it returns, never a replay of what it missed (datum 0.17 item 10).
- **MUST:** a subscription may carry a filter query in the search grammar. The daemon parses it once, refuses an invalid one as search does, and then sends only the Things that match: the snapshot holds the matching Things, a Thing that stops matching arrives as removed, and one that starts matching arrives as added. A client never parses a query (revision 22).

## 7. Search

- **MUST:** search runs against the in memory index, never by asking providers at query time.
- **MUST:** matching is fuzzy and partial, across title, aliases, searchable metadata, application name and the titles of the Thing's parents, weighted in that order. The matcher is WD8.
- **MUST:** a single query grammar, parsed by the daemon, supports free text plus filters by kind, application and provider (field names fixed in WE4). Consumers pass the raw text.
- **MUST:** each result carries a context line built by the daemon from the Thing's parents, application and kind, enough to tell similarly named Things apart.
- **MUST:** recency ranking is optional, off or on in configuration. It uses only the last focus time observed in this daemon's lifetime, held in memory and never stored (WR8).
- **MUST:** results are existing Things only, never suggestions for things that could be opened (WR1).

A search for stopbath should be able to return results like these, which WE4's ranking table uses as a fixture:

| Thing | Context |
|---|---|
| StopBath | GoLand · Project |
| StopBath / Actions | Firefox · Browser tab |
| SPEC.md | GoLand · StopBath · Editor tab |
| stopbath | Terminal · Session |
| StopBath documentation | Edge · Browser tab |

## 8. Focus

Focusing a Thing brings an existing resource into a state where the user can interact with it. Depending on the Thing, that may mean activating its application, raising its window, moving to its workspace, or selecting its browser tab, editor tab or terminal session. The provider decides which; consumers never need to know.

- **MUST:** a focus request is routed to the owning provider with the local id. If the id's epoch is stale, the result is not found without asking anyone. The result goes back to the consumer exactly as the provider reported it (WR11).
- **MUST:** a provider's focus attempt is bounded by a timeout, and an unanswered request reports failed, never pending forever.

## 9. The window providers

### macOS

- **MUST:** it reads window titles through the Accessibility API, not through the window list's name field. The window list only gives titles to a process with Screen Recording permission (WF1, WR15), and the Accessibility permission is needed to raise windows anyway.
- **MUST:** it lists regular applications through the workspace's running applications, reads each one's windows through its accessibility element, and watches for windows created, destroyed, retitled and focused through accessibility observers, falling back to a periodic resync.
- **MUST:** it coalesces changes before publishing them, so a window whose title changes many times a second becomes one update per window per interval. Experiment 1 saw two applications retitle their windows dozens of times a minute. The interval is an Appendix A value.
- **MUST:** it publishes only windows with a title and either a standard window subrole or a report that the window is minimised, whatever its subrole then. Experiment 1 found a Finder window with neither a standard subrole nor a title, which is not a window the user would search for. Experiment 16 found a minimised Firefox window reporting the subrole AXDialog; it is listed, so a window stays in search while minimised. A window of another subrole that is not minimised, such as a dialog, is not published.
- **MUST:** focusing activates the owning application, unminimises the window if needed (allowed under WR7, because focusing requires it), and raises it.
- **MUST:** a missing Accessibility permission puts the provider in degraded status, visible in the panel and in the CLI's providers command. It never fails silently (datum 0.15).
- **MUST NOT:** use private window server APIs, such as those for switching Spaces. Behaviour with Spaces and full screen windows is whatever the public APIs give. Experiment 2 recorded it: activating the application and raising the window brings forward a minimised window, a window on another Space and a full screen window, macOS moves to the window's Space, and the application takes typing at once.
- **MUST:** a raise whose application does not become active is reported as a failed focus with that reason, never assumed to have worked (WF8).


### Windows

Provisional until the Windows Plan reading and experiments 9 and 10. Every claim below about Windows behaviour is in Appendix A.

- **MUST:** it lists top level windows and their titles through public Win32 or UI Automation APIs (WD16), which are expected to need no special permission.
- **MUST:** it publishes only windows a user would switch to: visible, with a title, not tool windows, and not owned by another window. The exact rule comes from experiment 9.
- **MUST:** it watches for windows created, destroyed, retitled and focused through public event hooks, coalesces changes as the macOS provider does, and falls back to a periodic resync.
- **MUST:** focusing restores a minimised window and brings it to the foreground through public APIs. Windows restricts which process may set the foreground window (WF17); a focus that does not take is reported as a failed focus with that reason, never assumed.
- **MUST:** a window belonging to an elevated process, which a process without elevation cannot raise (WF18), is reported as a failed focus with that reason.
- **MUST NOT:** use undocumented APIs, such as those for moving between virtual desktops. Behaviour with virtual desktops is whatever the public APIs give, recorded by experiment 10.

## 10. The browser bridge

- **MUST:** one WebExtension serves every supported Chromium browser and Firefox. One native messaging host connects it to the daemon as a provider, so each browser's tabs and windows arrive through the same code.
- **MUST:** the extension reports tabs and windows from the browser's tab and window events, and focuses by activating the tab and focusing its window.
- **MUST NOT:** index private or incognito windows unless configuration enables it.
- **MUST NOT:** read page content. Title, URL and favicon only.
- **MUST:** the native host's manifest allows only this extension's id to launch it. Manifests are files in each browser's folder on macOS and are registered under the user's registry keys on Windows (Plan reading).
- **MUST:** the native host sends the browser's process id as an anchor (the host's parent process), so the associator can link tabs to the window provider's browser windows when the match is unambiguous.
- **MUST:** URLs are searchable metadata, subject to exclusion rules in configuration (for example, never index tabs whose host matches a banking domain).

### The accessibility tab source (not adopted, WD22)

- **Status:** not built. A second source, reading each browser's tab strip through the Accessibility API on macOS and UI Automation on Windows, was evaluated by experiments 16 and 17. WD22 chose the extension bridge alone, on both platforms, on 13 December 2026, on the evidence of experiments 15 and 17, whose results the author keeps privately.
- **Fallback:** it is reconsidered only if experiment 14 shows the extension or its native host refused on the Windows machine. If it is ever adopted, it is a provider through the same contract as every other (section 11), never reads page content, reports nothing from a browser whose private windows it cannot tell apart, and focuses a tab by the accessibility press action, never by synthesised clicks or keystrokes.

**Browsers in use.** On the author's Mac, Firefox. On the author's Windows machine, Edge is the browser in daily use; Chrome and Firefox are used from time to time. Edge is therefore the first browser for every Windows experiment and gate, and Chrome and Firefox follow.

Safari is outside this specification's delivery (WD10, section 20).

## 11. Protocol and transport

- **MUST:** on macOS the transport is a Unix domain socket in a per user directory that only the user can enter, with a socket only the user can read and write. On Windows it is chosen by WD15, with the same property: only the user's own processes can connect. The exact paths are decided in WE5.
- **MUST:** the transport sits behind one interface in `ipc` and `tfii-client`, so everything above it is the same on both platforms.
- **MUST:** on every accepted connection, the daemon checks the peer's user (its user id on macOS, its user's security identifier on Windows) against its own and refuses a mismatch (WD6 covers going further).
- **MUST:** every connection starts with a hello naming the protocol version and the role (consumer or provider). The daemon refuses an unsupported major version, with a reason.
- **MUST:** capabilities are discoverable: kinds offered, filter fields, and the operations each role may call.
- **MUST:** consumer operations are: list, search, get one Thing, focus, list providers with each live session's instance label and status, and subscribe to changes. Provider operations are the lifecycle in section 5.
- **MUST:** messages are bounded before parsing, unknown fields and methods are rejected, and every field has a bound from the schema (datum 0.10).
- **MUST:** the protocol carries no operation that runs a command, opens a path or launches anything (WR1, WR14). Focus is the only action that crosses to a provider.
- **MUST:** the framing and encoding are language neutral and versioned (WD4), so a shell, Swift, TypeScript or any other language can speak it without linking anything.

## 12. Command line interface

- **MUST:** the executable is `tfii`, chosen to avoid collisions (WF2).
- **MUST:** it is a thin client over `tfii-client`, with no logic the daemon owns.
- **MUST:** it offers these commands, each with human output and a stable machine output (a flag) generated from the schema types:

| Command | Takes | Does |
|---|---|---|
| `list` | an optional filter query | Lists current Things |
| `search` | query text | Lists ranked results with context |
| `focus` | a Thing id, or query text with the only match flag | Focuses the Thing |
| `providers` | nothing | Lists providers and their live sessions, each with its instance label, status and degraded reasons |
| `kinds` | nothing | Lists registered kinds |
| `watch` | an optional filter query | Streams changes, starting from a snapshot. The query is sent with the subscription and applied by the daemon (section 6) |
| `summon` | nothing | Opens the link `tfii://summon`, so the panel appears as if the trigger were pressed (section 13). It needs no daemon, and fails with the panel unavailable exit code when no application answers the link |

- **MUST:** focus by query refuses when the query matches more than one Thing, and lists the matches instead, so a macro pad never focuses a guess.
- **MUST:** exit codes are fixed and distinct: 0 success, 1 failure (any other error, explained on standard error), 2 usage (a bad command line, or a query the daemon refuses as invalid), 3 not found, 4 ambiguous, 5 focus failed, 6 daemon unavailable, 7 panel unavailable.
- **MUST:** human output strips terminal control characters from provider supplied text, because a tab title containing escape sequences could otherwise rewrite the user's terminal.

## 13. The search panel

The primary interface: a lightweight, keyboard driven search panel. It introduces no workspace management of its own.

- **MUST:** it is a consumer of the protocol and owns nothing else.
- **MUST:** one configured summon trigger summons it above the current desktop context, and it accepts typing at once. The trigger is a double tap of Right Command unless configured otherwise. Configuration may name either:
  - a double tap of any single modifier on one side: left or right Option, Command, Shift or Control; or
  - a key chord: one or more modifiers with one other key, such as Option and Space.
- **MUST:** a double tap is two presses and releases of that modifier within the configured interval, with no other key or modifier pressed at any point between the first press and the second release. A modifier held for longer than the interval, or used in a chord such as Option and a letter, never counts, so typing special characters can never summon the panel.
- **MUST:** a key chord is registered as a system hot key (`RegisterEventHotKey`), which delivers the chord to the panel instead of the frontmost application. It needs no permission at all: experiment 8 registered and received chords with nothing granted and no prompt, and a chord nothing else binds was withheld from the frontmost application (Appendix A). A chord that another application or macOS already binds is delivered to both, and registration still succeeds (experiment 8: Option and Space also opened ChatGPT, Command and Space also opened Spotlight), so a clash cannot be detected at registration. Registration that does fail is shown plainly, naming the chord.
- **MUST:** the double tap is detected by a passive global event monitor in the panel process, which needs the Accessibility permission only, not Input Monitoring, keeping it within WR15. Experiment 7 verified this on macOS 27.2.1: with Accessibility granted and Input Monitoring never granted, the monitor received every modifier change in every application tried, and the listen event checks reported access granted (Appendix A). The monitor only observes key presses, never consumes or alters them, so the key keeps its normal meaning in every other application (WR7).
- **MUST:** if a later macOS version requires Input Monitoring for observing modifier keys, WR15 rules out the double tap. Key chords keep working, because they need no monitor. Work on the double tap stops, and the author decides its replacement, asked in the datum's five part form. It is never resolved by requesting Input Monitoring.
- **MUST:** the panel checks its Accessibility trust at start and whenever the monitor reports nothing, and shows a missing grant plainly. Without the grant the monitor installs without error and receives almost nothing (experiment 7).
- **MUST:** on Windows, the panel offers the same two trigger forms. A double tap is detected by a low level keyboard hook, expected to need no permission or elevation; a chord is registered with the system hot key API. The Windows default trigger is a key chord (WD18). The double tap is an opt in, offered once experiment 12 has shown the low level keyboard hook works on the machine. Which chord is the default, and the Windows clash table, come from experiment 12, and are Appendix A values until then.
- **MUST:** while the panel is open, a single press of Escape dismisses it, and so does the summon trigger.
- **MUST:** the double tap detector is a pure state machine, separate from the event monitor, so its timing rules are tested without a keyboard.
- **MUST:** configuration warns, naming the clash, when the summon trigger is one that macOS or a common application is known to bind (WF5), and accepts it, because the user may have turned that binding off. The warning is shown once, when the trigger is first set or changed, and not again on later starts; the panel remembers which trigger it last warned about. The list of known clashes is one table, recorded in Plan; it names Claude desktop's double Option, JetBrains IDEs' double Shift and double Control, macOS's optional double Command for Siri, and chords known to be bound, such as Command and Space for Spotlight and Option and Space for ChatGPT and Claude desktop. An unparseable trigger, a chord with no modifier, and a chord whose only modifier is Shift on a character key (a letter, digit, punctuation or Space, which as a system hot key would take that character from every application) are refused. The trigger's configuration text is at most 64 UTF-8 bytes, checked before parsing (both accepted by the author on 12 December 2026).
- **MUST:** the default double tap interval is 350 milliseconds, configurable from 100 to 1000 milliseconds inclusive (accepted by the author on 12 December 2026); a value outside the range is refused, never clamped. The interval bounds the time from the first press to the second, and how long each press is held; the summon fires on the second release. Experiment 7 measured the author's double taps at 110 to 280 milliseconds from first press to second.
- **MUST:** the panel documents the remaining limitation (WF6, WF16): Secure Keyboard Entry does not stop the summon, because modifier changes still reach the monitor, but it appears to withhold other key presses, so while it is on the detector cannot see a letter typed between the two taps.
- **MUST:** results update as the user types. Keyboard navigation and confirmation focus the selected Thing; the panel dismisses itself after a successful focus, and dismisses without acting when it loses focus.
- **MUST:** Thing kinds and applications are told apart by icon and text label, never by colour alone (datum 0.16).
- **MUST:** the panel's look comes from a theme: a set of named design tokens (colours, font, outline, glow, corner radius) in one format defined once under `shared/`, which both panels read, so no colour or size is written in either panel's code.
- **MUST:** the default theme is Thyme, the scheme of the author's Thyme clock: a near black violet panel (`#12131c`), neon violet text (`#f894f8`), dimmer violet for secondary and context text (`#e48be6`, `#d583d7`), a one unit violet outline (`#f59ef3`) with a soft glow of the same hue, rounded corners, and JetBrains Mono. The selected row inverts: panel coloured text on the violet. Exact values are taken from Thyme's theme and recorded in Plan.
- **MUST:** a second built in theme, System, follows the platform's own appearance: light or dark as the system is set, increased contrast, the system accent colour, and the system font. Where a platform colour falls short of the contrast rule below, System draws it stronger, by the least change that meets the rule, as `shared/theme/README.md` describes.
- **MUST:** the user chooses the theme in configuration, and may add their own themes as files in the configuration folder. A theme file with an unknown token, a missing token or a malformed value is refused, naming the problem, and the last good theme stays in use.
- **MUST:** every built in theme meets WCAG AA contrast for every text size and for the outline and selection, checked in WE9 and WE12. A user theme that falls short is applied with a warning naming the token pair and its ratio, because the user chose it.
- **MUST:** when the system asks for increased contrast or reduced transparency, the glow is turned off and the outline drawn solid, whatever the theme.
- **MUST:** it is fully usable with VoiceOver, announces the result count as it changes, and respects reduced motion.
- **MUST:** a failed focus is shown in the panel with the provider's reason, not swallowed.
- **MUST:** it uses native components on each platform: Swift and AppKit on macOS (WD3), C# and WinUI 3 on Windows (WD17). Both panels are consumers of the same protocol and the same theme format, and follow every rule in this section.

### The summon link

- **MUST:** each panel app registers the URL scheme `tfii`, and opening `tfii://summon` summons the panel exactly as the trigger does: above the current desktop context, accepting typing at once, and dismissed the same ways. On macOS the scheme is declared in the app's information property list; on Windows it is registered under the user's own classes key, needing no administrator rights, by the installer (WE13).
- **MUST:** the link takes nothing else. Any other host, a path, a query or a fragment is refused: the panel is not shown, and the refusal is counted with its category, never echoing the link's text. A link is untrusted input, since a web page or another application can open one, so it carries no search text, no Thing id and no action; it can only show the panel, which the user then drives.
- **MUST:** opening the link while the panel is already shown leaves it shown and focused, and does not clear the query.
- **MUST:** summoning by link is subject to the same rules as the trigger: if the panel cannot take focus, that is shown, not swallowed.

### Tray icon

Each panel app shows an icon in the menu bar on macOS and the notification area on Windows, as the author's Thyme and Punchline do, in the same style.

- **MUST:** the icon is an interrobang (‽) on a rounded square tile: the tile filled with the theme's panel colour, edged with the theme's outline colour, and the interrobang in the theme's primary text colour. With the Thyme theme that is a near black violet tile, a violet outline and a neon violet interrobang, matching Thyme's and Punchline's icons. The tile's corner radius is 22% of the icon's size and its outline one sixteenth of it, at least one pixel, as theirs are.
- **MUST:** the interrobang is drawn as shapes, not as a character from a font: a question mark's hook and stem with an exclamation mark's bar through the stem, sharing one dot. Its strokes are snapped to whole pixels so it stays sharp at 16 pixels.
- **MUST:** the icon is drawn at run time by `shared/rust/tfii-tray-icon`, a pure crate with no platform code, into a pixel buffer at the size the system asks for, from 8 to 256 pixels, and redrawn when the theme, the display scale or the daemon's state changes. No icon file is shipped. On macOS the image is not a template, so the theme's colours are kept. With the System theme, the icon is a template image drawn in the system's own menu bar colours instead.
- **MUST:** when the daemon cannot be reached, or a provider reports itself degraded, the icon is drawn muted, as Punchline's is when it cannot act, and the menu says why. It is never only the colour that tells the user (datum 0.16): the menu's status line and the icon's accessible description say it too.
- **MUST:** clicking the icon opens its menu:
  - a status line: the daemon connected or not, and each provider's state;
  - Search, which summons the panel, showing the configured trigger;
  - Panel style, native or drawn (WD21);
  - Theme, listing the built in and user themes;
  - Start at login;
  - Quit, which quits the panel app only, never the daemon.
- **MUST:** the icon and menu are reachable by keyboard and screen reader: on macOS through VoiceOver and the menu bar's keyboard navigation, on Windows through Win+B and arrow keys, as Thyme documents. The icon's accessible description is "The fuck is it?" with the status.
- **MUST:** configuration may hide the icon (`show_in_tray`, true by default), because the trigger is the main way in. Hiding it never hides a failure: one the panel would show is still shown when summoned.

### The drawn panel (experiment, WD21)

Beside the native panel, each panel app offers a drawn panel: the same panel drawn by tfii itself into a pixel buffer, as the author's Thyme clock draws itself, so it looks the same on both platforms. It exists so the author can compare the two styles in daily use; one is retired afterwards (WD21).

- **MUST:** the panel style is chosen in configuration, `native` or `drawn`. Native is the default. A change takes effect at the next summon, without a restart.
- **MUST:** the drawn panel follows every rule in this section except where a rule below says otherwise. It reads the same theme files and tokens, takes the same trigger, talks to the daemon through the same view model and client, and dismisses and focuses the same way. Only the drawing and the presenting differ.
- **MUST:** drawing is done by `shared/rust/tfii-drawn-panel`, a pure crate with no platform code that lays out a frame from the view model's state and the theme and returns a premultiplied BGRA buffer. It declares `#![forbid(unsafe_code)]`. Each panel app links it through `tfii-drawn-panel-ffi`, a C ABI crate on the unsafe list, and adds only a presenter: on macOS a non activating borderless panel whose layer shows the buffer as its contents; on Windows a layered window updated with `UpdateLayeredWindow`.
- **MUST:** text in any script is drawn correctly: shaped (with `rustybuzz`), laid out in both directions (with `unicode-bidi`), and drawn from the theme's font with the system's fallback fonts for characters it lacks, found through CoreText on macOS and DirectWrite on Windows. No title is drawn as empty boxes. Spike S2 drew CJK, emoji and Arabic titles as boxes without these.
- **MUST:** typing goes through the platform's text input system, so dead keys, input methods with marked text, dictation and the character viewer work: `NSTextInputClient` on macOS, and `WM_CHAR` with input method composition on Windows. Paste into the query works. Text selection within the query and the mouse are not required while the drawn panel is an experiment.
- **MUST:** the drawn panel is tested with golden images: whole frames rendered on any host and compared with stored images, at 100% and 200% scale, for every built in theme and for every state the view model can be in. A planted change of one colour token is seen to fail them.
- **MUST:** while it is an experiment, the drawn panel exposes the query field, the result count and the result list with the selected row to VoiceOver and Narrator, and announces the count and the selected row as they change. Full parity with the native panel (actions on rows, hit testing, scrolling into view) is required only if it is to replace the native panel (WD21). While a screen reader is running, the native panel is shown whatever the setting, with a notice saying why.
- **MUST:** the drawn panel keeps its frame buffers only while shown, and releases them on dismissal, so it holds no more memory while hidden than the native panel does. It adds no more than 2 MB to either panel app's size (Appendix A).
- **MUST NOT:** record which panel style is used or for how long. The comparison is the author's own judgement; WR8 rules out keeping a history of activity.

## 14. External consumers

tfii is meant to be infrastructure for other desktop tools, but nothing in its normal operation depends on any of them.

- The Front Buttons can discover Things, bind them to keys and issue focus requests without its own browser, IDE or terminal integrations (WF3).
- Shell scripts, macro pads, desktop automation tools, alternative search interfaces, accessibility tools and local development tooling can do the same through the CLI's machine output or the protocol directly.

## 15. Configuration and lifecycle

- **MUST:** one configuration file, in a `tfii` folder in the user's Application Support folder on macOS and in the user's roaming application data folder on Windows. It holds:
  - the summon trigger (a double tapped modifier or a key chord) and the double tap interval
  - enabled providers
  - alias rules
  - recency on or off
  - the panel theme (section 13)
  - private window indexing
  - exclusion rules (by application, kind, or URL host)

  Unknown keys are rejected, and an invalid file leaves the last good configuration running, with the reason logged and shown.
- **MUST:** the daemon starts at login, through a LaunchAgent on macOS and by the mechanism WD19 settles on Windows.
- **MUST:** which providers tfii owns comes from one table built into the daemon, giving each owned provider id and whether it runs as a single instance. It never comes from a provider's hello, because that would mean trusting the provider to describe itself. The daemon refuses a second concurrent session for a single instance owned provider id, so nothing can run alongside the real window provider claiming to be it.
- **MUST:** providers whose lifecycle tfii owns (in this delivery, the window provider) each run under their own LaunchAgent on macOS, which keeps them running and restarts them with launchd's throttling (WD2), and under the WD19 mechanism on Windows. The daemon never launches a provider. A new session from an owned provider after an unexpected end is counted as a restart and reported through the daemon.
- **MUST:** on Windows, nothing tfii installs or runs needs administrator rights; it installs per user.
- **MUST:** on macOS, the panel is installed in an Applications folder, `/Applications` or the user's own. macOS cannot resolve an application outside one, so System Settings cannot list it for the Accessibility grant (WF15).
- **MUST:** providers whose lifecycle belongs to another application are never started, kept running or restarted by tfii. In this delivery that is the browser bridge's native host, which the browser starts and stops. When such a provider's session ends, its Things are removed (WR9), the end is reported, and nothing is counted as a failure or retried.
- **MUST:** the configuration holds no Thing data.

## 16. Decisions

Asked in the datum's five part form during Plan. Recommendations are labelled as such.

| ID | Decision | Options | Recommendation or resolution | Blocks |
|---|---|---|---|---|
| WD1 | Names | | **Resolved:** The fuck is it?, short name and executable `tfii`, daemon `tfiid`, configuration folder `tfii`. Plan confirms nothing on a stock macOS install already answers to `tfii` or `tfiid` | |
| WD2 | How built in providers run | (a) their own executables, launched by the daemon; (b) their own executables, each launched by its own LaunchAgent; (c) the daemon's binary run as separate processes; (d) threads inside the daemon | **Resolved:** (b). The rule was to choose whichever launch keeps the grant on the provider alone. In experiment 3, a provider launched by the daemon had its Accessibility request attributed to the daemon as the responsible process, which is the outcome (a) risked; as its own launchd job, the provider held the grant alone. (c) and (d) share the daemon's identifier, so they contradict section 22. Applies only to providers whose lifecycle tfii owns (section 15) | |
| WD3 | Panel technology | A Swift AppKit app consuming generated Swift types; Rust with Objective-C bindings | **Resolved (reaffirmed in revision 16):** Swift. The panel is a pure consumer, so the language boundary costs nothing, and AppKit panels, global event monitors and VoiceOver are first class there. The core stays Rust. Spike S1 tried one Rust panel for both platforms and kept native | WE9 |
| WD4 | Wire format | JSON-RPC 2.0 as newline delimited JSON; length prefixed JSON; a binary format | JSON-RPC 2.0 over newline delimited JSON: every language can speak it, and it is readable when debugging. Bounds are enforced per line | WE2 |
| WD5 | Schema direction and code generators | The schema as source, generating Rust, Swift and TypeScript; Rust types as source, generating the schema | **Resolved:** the schema as source, since the protocol must outlive any one language. Rust from `typify`; TypeScript from `json-schema-to-typescript`, with run time bounds from `ajv` compiled from the same schema; Swift from `shared/rust/tfii-swift-codegen`, because no existing Swift generator keeps the schema's strictness (WF9). Recorded under datum 0.13 in the shared Plan record | WE2 |
| WD6 | Authorisation beyond same user | Same user only; also an allowlist of provider ids in configuration; also code signature checks on peers | Same user, plus provider registration only for provider ids enabled in configuration. An enabled provider id accepts every session up to the concurrent session bound, so browser instances need no listing in advance. Code signature checks are a later hardening, recorded as an accepted risk until then | WE5 |
| WD7 | Showing associated Things | Collapse the generic one into the richer one; show both, grouped | Collapse: a browser window from the window provider is shown as the context of its tabs, not as a second result | WE3, WE4 |
| WD8 | Fuzzy matcher | `frizbee`; `nucleo-matcher` | **Resolved:** `frizbee`: MIT, maintained, and fastest in experiment 6. `nucleo-matcher` ranks short queries slightly better but is MPL-2.0 and unreleased since 2024. Tie breaks belong to `search`'s ranking, not the matcher | |
| WD9 | How the panel is summoned | | **Resolved:** a configured trigger, by default a double tap of Right Command, detected by a passive global event monitor, which experiment 7 showed needs only Accessibility; or a configured key chord, registered as a system hot key. If a later macOS version changes the monitor's permission, section 13's stop applies to the double tap. An event tap is ruled out because it needs Input Monitoring (WR15); a registered hot key alone cannot detect a double tap, so it serves chords only; Escape is ruled out because the frontmost application acts on it | WE9 |
| WD10 | Safari | A Safari web extension in a containing app; a scripting based provider | Outside this delivery. Both routes need packaging or permissions out of proportion to it; revisit under section 20 | |
| WD11 | Minimum macOS and Windows versions | Read in Plan | The oldest version whose Accessibility and extension behaviour Plan verifies. So far only macOS 27.2.1 has been verified (experiments 1 to 4 and 7), so the minimum is 27.2 unless an older version is tested before WE7. The Windows minimum is the oldest version experiments 9 to 14 cover | WE7, WE11 |
| WD12 | Signing | | **Resolved:** reuse the signing identity The Front Buttons already uses. A signing certificate belongs to the developer, not to one app, so it can sign every tfii executable. Each tfii executable gets its own identifier, distinct from The Front Buttons' and from each other's, because macOS keys permission grants to the designated requirement, which for this certificate is the identifier and the signing certificate's leaf hash, with no team (WF7). The identity is the self signed certificate `The Front Buttons Signing`. Experiment 4 confirmed a grant survives a rebuild that changes the code. Identifiers: `io.github.thescottbot.tfiid`, `io.github.thescottbot.tfii-provider-macos-windows`, `io.github.thescottbot.tfii-panel`, `io.github.thescottbot.tfii-browser-native-host` | WE10 |
| WD13 | Licence | | **Resolved:** MIT | |
| WD14 | Extension distribution | Chrome store, Firefox signed unlisted, or developer installs | Developer install for Chromium browsers first; a self distributed signed build for Firefox, because regular Firefox only keeps signed extensions installed | WE8 |
| WD15 | Windows transport | A named pipe whose security descriptor admits only the user; a Unix domain socket, which Windows also supports | A named pipe restricted to the user's security identifier, with the client's user checked from its process token on connect. Native to Windows, and its access control is well documented; Windows Unix sockets have weaker peer credential support. Choose after the Windows Plan reading and experiment 11 | WE5 Windows transport |
| WD16 | Windows window enumeration | Win32 window enumeration with event hooks; UI Automation | Win32 enumeration and event hooks, with UI Automation only where Win32 gives too little. Choose after experiment 9 | WE11 |
| WD17 | Windows panel technology | C# and WinUI 3 consuming generated C# types; Rust with the `windows` crate and native controls | **Resolved (revision 16):** C# and WinUI 3, by analogy with WD3: native components and first class Narrator support, with the protocol types generated by a C# generator beside `tfii-swift-codegen`. Author decision after spike S1; the Windows Plan reading and experiments may still raise findings against it | WE12 |
| WD18 | Windows default summon trigger | A double tap of a modifier that exists on Windows keyboards; a chord | **Resolved (revision 26):** a key chord, registered with the system hot key API. The double tap, which needs a low level keyboard hook, is an opt in, offered once experiment 12 has shown it works on the machine. Right Command does not exist on Windows keyboards, Right Alt is AltGr on many layouts, and JetBrains binds double Control and double Shift on Windows too (WF19, WF20). Which chord is the default comes from experiment 12. Author decision on 13 December 2026, on the evidence of experiments 15 and 17, whose results the author keeps privately | WE12 |
| WD22 | Browser tab source | The extension bridge; the accessibility tab source; both, with the accessibility source used where the extension is absent or refused | **Resolved (revision 26):** the extension bridge only, on both platforms. The accessibility tab source is not built (section 10); it is a recorded fallback, reconsidered only if experiment 14 shows the extension or its native host refused on the Windows machine. Author decision on 13 December 2026, on the evidence of experiments 15 and 17, whose results the author keeps privately | WE8 |
| WD21 | Panel style | Keep the native panel; keep the drawn panel; keep both | **Open until the retirement review:** both are built, native the default and drawn an opt in experiment (revision 18). The review is held when the author has used both styles daily on both platforms; the author chooses, and the other style, its code and its tests are removed. If the drawn panel is kept, its accessibility reaches full parity with the native panel's and section 13's native rule is rewritten before the native panel is removed | WE14, WE15 |
| WD20 | Windows code signing | Sign every Windows executable with a certificate the work machine trusts; leave them unsigned | **Resolved for now (revision 26):** the Windows executables ship unsigned. Revisited after experiments 9 to 13; tfii never asks for a policy exception on the author's behalf. Author decision on 13 December 2026, on the evidence of experiments 15 and 17, whose results the author keeps privately | WE13 |
| WD19 | Windows login start and supervision | A per user scheduled task with a logon trigger and restart on failure; the user's Run registry key; the daemon supervising | A per user scheduled task for the daemon and for each owned provider, mirroring the LaunchAgents and needing no administrator rights. Choose after experiment 13 | WE13 |

## 17. Plan

Produces `docs/evaluation/ACTUAL_CONTRACT_EVALUATION.md`, under `shared/` and in each product directory.

**Read:**

- Apple documentation for the Accessibility API (windows, observers, raise and main attributes), running application activation, `NSPanel` key window behaviour, and global event monitors
- the Chrome and Firefox documentation for native messaging host manifests, allowed origins and paths on macOS
- the candidate crates for Objective-C bridging, fuzzy matching, schema code generation and serialisation, plus Swift and TypeScript generators
- how macOS attributes permission grants to child processes and to code identity
- Microsoft documentation for window enumeration, event hooks, foreground window rules, UI Automation, virtual desktops, low level keyboard hooks, hot key registration, named pipe security, scheduled tasks, and User Interface Privilege Isolation
- the Chrome, Edge and Firefox documentation for native messaging host registration on Windows
- the reference implementations

**Experiments, on the author's Mac:**

1. Enumerate windows of a dozen common applications through the Accessibility API without Screen Recording. Record titles obtained, windows missed (other Spaces, full screen, minimised), and observer reliability.
2. Raise a window on another Space and a minimised window. Record what the public APIs do.
3. Build the window provider as its own signed executable. Launch it from the daemon, then from its own LaunchAgent. For each, record which executable macOS asks to grant Accessibility to and which one the grant attaches to (WD2).
4. Rebuild with the reused signing identity, and record whether the Accessibility grant survives a rebuild, and that it does not carry over to or from The Front Buttons (WD12).
5. Load the extension in Firefox with the native host, and record tab events, focus behaviour, and whether focusing a tab brings the browser to the front. The Chrome and Edge parts run on the author's Windows machine as experiment 14 (revision 13).
6. Measure search latency against a synthetic registry of 5,000 Things, and idle CPU with the window provider running.
7. Before granting anything, start the panel's monitor and record every permission prompt macOS shows, and which System Settings list the panel appears in. Then grant the panel Accessibility only, and double tap each candidate modifier over a dozen common applications, including a JetBrains IDE and a terminal with Secure Keyboard Entry on and off. Record detection, any application or macOS feature that acts on the double tap (for the clash table), whether Secure Keyboard Entry hides modifier changes, and a comfortable default interval.
8. With no permission granted, register a key chord as a system hot key in the panel, and press it over a dozen common applications. Record whether it is delivered, whether the frontmost application also receives it, any permission prompt, and what registration reports for a chord another application already holds.

**Experiments, on the author's Windows machine, which is a managed work machine (WF21):**

9. Enumerate top level windows of a dozen common applications, including a JetBrains IDE, a browser, a terminal, a Store application and an elevated application. Record titles obtained, what the publishing rule must filter, windows on other virtual desktops, minimised windows, and event hook reliability (WD16).
10. Focus a window from a background process with no window of its own: a minimised window, a window on another virtual desktop, and an elevated application's window. Record what the public APIs do, and which focuses are refused (WF17, WF18).
11. Create a named pipe restricted to the user, connect as the user, and confirm another user's process is refused; read the client's user from its process token (WD15).
12. Install a low level keyboard hook with no elevation, and double tap each candidate modifier over a dozen common applications, an elevated application and the sign in prompt. Register a chord with the system hot key API, including one another application already holds, and record what registration reports. Record detection, anything that acts on each double tap (the Windows clash table), and a comfortable interval (WD18, WF19, WF20).
13. Create a per user scheduled task with a logon trigger and restart on failure, without administrator rights; kill its process and record the restart (WD19).
14. Load the extension in Edge first, then Chrome and Firefox, on Windows with the native host registered under the user's registry keys, and record tab events, focus behaviour, and whether focusing a tab brings the browser to the front.
15. Run on 13 December 2026; its results are held privately by the author. Run first, before the others: record the work machine's policies that bear on tfii, by reading them rather than by trying to get round them. Whether an unsigned executable runs from the user's own folders (application control, SmartScreen); whether the browsers allow an extension that is not from their stores, and a native messaging host registered per user (the browsers' extension and native messaging policies); whether a per user scheduled task and a low level keyboard hook are allowed; and what endpoint security reports for each. Nothing in this experiment changes a policy or asks for an exception (WF21, WD20).
16. On the Mac, with Firefox and only the Accessibility permission tfii already holds, read the tab strip of every window: on the current Space, another Space, full screen and minimised. Record which tabs and titles are exposed, whether the active tab's URL is, whether a private window can be told apart, which change notifications arrive for a tab added, retitled, moved and closed, and whether pressing a tab element selects it and the window can then be raised. Measure Firefox's CPU and memory with and without the tree being read, at 10 and 100 tabs (WD22).
17. Run on 13 December 2026; its results are held privately by the author. On the Windows machine, after experiment 15, repeat experiment 16 through UI Automation with no elevation: Edge first, then Chrome and Firefox. Also record whether reading the tree turns on the Chromium browsers' full accessibility mode, its cost at 10 and 100 tabs, which UI Automation events arrive, and whether the machine's endpoint security reports anything (WD22, WF21).

**Exit:** the datum's Plan exit, with the open decisions answered or explicitly open. The Windows experiments block only the phases that name them (WE5's Windows transport, WE8's Windows manifests, WE11, WE12, WE13); every other phase may proceed. Experiment 15 comes first on the Windows machine, because a policy it finds can change every other Windows experiment.

## 18. Execute

Each phase carries the datum's five headings.

### WE1: workspace and checks

- **Work:**
  - the Module B layout as a Cargo workspace plus the macOS panel project
  - clippy at its strictest, rustfmt, and the Swift formatter in strict mode, with warnings as errors
  - the unsafe allowlist check
  - the crate dependency direction check
  - a cross language duplicate code detector
  - generated type drift checks
  - the prose and typography scan
  - CI on a macOS runner and a Windows runner: every platform neutral crate builds and tests on both, and each platform's own code on its own runner
  - one CI job on a pinned nightly toolchain running Miri over the codec and grammar tests and a short fuzz run (datum 0.10); every other job builds on stable
  - trunk based git hooks (pre-commit, commit-msg, pre-push) and a commit message check of the Conventional Commits rules with a required scope and body and no attribution line; every check is listed once in `.githooks/checks.sh`, which the hooks and CI both run, and commit messages are checked after a recorded history baseline
- **Excluded:** behaviour.
- **Assumptions to verify:** runner availability and tool versions.
- **Tests first:** each check fails on a planted violation before it passes on the real tree. The planted violations are: `unsafe` in `registry`; `search` importing `ipc`; one product depending on another; a duplicated block; a hand edit to a generated type; and an en dash.
- **Done when:** every planted failure is recorded, CI is green, and the author reproduces this on a clean machine.

### WE2: protocol schema and codec

- **Work:** the schema for hello, roles, capabilities, Things, every operation and every provider message, with version rules; generated Rust types; the bounded codec (WD4, WD5).
- **Excluded:** transport.
- **Assumptions to verify:** generator behaviour (Plan reading).
- **Tests first:**
  - every message round trips
  - unknown fields, unknown methods, oversized lines and missing required fields are rejected
  - version negotiation for equal, minor ahead and major mismatch
  - a fuzz harness on the codec
- **Done when:** green, with the fuzz run recorded.

### WE3: registry

- **Work:** the store, epochs and continuity levels, the parent tree, alias rule application, the associator, the change feed, snapshot reconciliation, and removal on session end.
- **Excluded:** search ranking; transport.
- **Assumptions to verify:** anchor availability from experiments 1 and 5.
- **Tests first:**
  - a stale epoch never resolves (WR13)
  - a provider's Things all vanish when its session ends (WR9)
  - an ambiguous anchor match is not associated
  - an orphaned child is kept without its parent
  - snapshot reconciliation adds, changes and removes correctly
  - two concurrent sessions of one provider id: ending one removes only its Things, and the other's ids keep resolving
  - a durable id already held by a live session is refused when another session of that provider id reports it
  - property tests showing the parent tree never forms a cycle
- **Done when:** green.

### WE4: search

- **Work:** the index, matcher (WD8), weighting, query grammar and filters, context lines, recency in memory, and alias matching.
- **Excluded:** presentation.
- **Assumptions to verify:** experiment 6.
- **Tests first:**
  - a ranking table of queries against a fixture registry, including the StopBath table in section 7, where all five rows appear in the first ten results, and every Thing whose own title matches ranks above every Thing that matches only through a parent's title
  - grammar acceptance and rejection, plus a fuzz harness on the grammar
  - context lines for nested Things
  - recency changing order only when enabled
  - a latency benchmark against the Appendix A target
- **Done when:** green, with the benchmark recorded.

### WE5: IPC server, client library and supervision

- **Work:** the socket with directory and file permissions; peer user checks; role handling; consumer operations; provider sessions; subscriptions without replay; focus routing with timeouts; recognising a new session after an unexpected end as a restart; the `tfii-client` library; the provider contract suite and both doubles (WD2, WD6).
- **Excluded:** concrete providers and consumers; launching or supervising any provider (WD2).
- **Assumptions to verify:** the socket path; on Windows, WD15 and experiment 11.
- **Tests first:**
  - a connection from another user id is refused (simulated at the peer check boundary)
  - a provider id not enabled in configuration is refused
  - an enabled provider id accepts several concurrent sessions, up to the bound, and refuses the next
  - a second concurrent session of a single instance owned provider id is refused
  - a provider declaring itself owned in its hello changes nothing
  - a disconnecting subscriber gets a fresh snapshot, not a replay
  - a filtered subscription: the snapshot holds only matches; a Thing that stops or starts matching arrives as removed or added; an invalid query is refused as search refuses it
  - a provider that never answers a focus returns failed at the timeout
  - after a provider's session ends unexpectedly, its old ids go stale
  - a new session from the same owned provider after an unexpected end is counted as a restart, and the daemon starts nothing itself
  - a provider whose lifecycle belongs to another application is never restarted, and its session ending is not counted as a failure
  - the provider double passes the contract suite
- **Done when:** green, plus the author freezes the Thing and protocol contracts.

### WE6: command line interface

- **Work:** the commands, human and machine output, the exit codes, the only match focus flag, and control character stripping.
- **Excluded:** anything the daemon owns.
- **Assumptions to verify:** none beyond WE5.
- **Tests first:**
  - every exit code
  - ambiguous focus is refused and the matches listed
  - machine output validated against the schema
  - a title with escape sequences printed safely
  - `summon` opens exactly `tfii://summon` through the platform's link opener (behind a test double), and exits with the panel unavailable code when nothing answers it
- **Done when:** green.

### WE7: macOS window provider

- **Work:** section 9 in full: enumeration, observers, resync, focus, degraded status and anchors.
- **Excluded:** private APIs; anything needing a WR15 permission.
- **Assumptions to verify:** WD11.
- **Tests first:**
  - the provider passes the contract suite against the daemon double, with the Accessibility layer behind a test double
  - degraded status appears when the permission check reports no grant
  - a burst of title changes on one window publishes one update per coalescing interval
  - a window without a title is never published, nor one without a standard subrole unless it reports itself minimised
  - a raise whose application does not become active returns a failed focus with that reason
- **Done when:** green, plus an author gate: on the author's Mac, windows from at least ten applications are found and focused, a minimised window is restored, and a revoked permission shows as degraded.

### WE8: browser bridge

- **Work:** the TypeScript project, with strict mode and lint and warnings as errors, joining CI; the extension (TypeScript, using generated types); the native host on both platforms, manifests for each supported browser on each platform, private window exclusion, URL exclusion rules, and the process id anchor (WD14).
- **Excluded:** Safari; page content.
- **Assumptions to verify:** experiment 5; on Windows, experiment 14. WD22 is decided (revision 26): WE8 builds the extension bridge only, on both platforms, and no accessibility tab source. If experiment 14 shows the extension or its native host refused on the Windows machine, the author reconsiders WD22's fallback before WE8's Windows author gate.
- **Tests first:**
  - the native host passes the provider contract suite
  - extension logic is tested against a fake browser API for tab added, retitled, moved and closed, and for private window exclusion
  - the host refuses to start for any other extension id
- **Done when:** green, plus an author gate: tabs from Firefox on the Mac, and from Edge on the Windows machine, then Chrome and Firefox there when installed, are found and focused by search, and a private window's tabs are absent.

### WE9: search panel

- **Work:** section 13 in full, with the double tap summon (WD3, WD9).
- **Excluded:** workspace management of any kind.
- **Assumptions to verify:** Plan reading for panel key behaviour.
- **Tests first:**
  - view model tests for typing, navigation, confirmation, dismissal and failure display against a client double
  - double tap detector tests: two taps inside the interval summon; outside it, nothing; a modifier held past the interval never counts; any key or other modifier between the taps resets; Option with a letter never counts; left and right sides are never confused
  - configuration warns on every trigger in the clash table, naming the clash, and accepts it; the warning is shown once per trigger, again only when the trigger changes
  - configuration parses every double tap and chord form, and refuses an unparseable trigger, a chord with no modifier, a Shift only chord on a character key, and text over 64 bytes
  - a chord whose registration fails is shown to the user, naming the chord
  - a chord in the clash table, such as Command and Space, warns on configuration even though registration succeeds
  - automated accessibility checks
  - token contrast checks for every text size, in every built in theme
  - theme files: both built in themes parse; an unknown, missing or malformed token is refused, naming it, and the last good theme stays; a user theme below contrast is applied with a warning naming the pair and ratio
  - increased contrast and reduced transparency turn the glow off
  - tray icon: golden images at 16, 18, 22, 32 and 44 pixels for each built in theme, active and muted; any size outside 8 to 256 refused; a planted change of one colour token seen to fail
  - tray menu: each item does what it says against a client double; the daemon unreachable mutes the icon and states why in the status line and the accessible description
  - the link: `tfii://summon` summons; every other host, a path, a query, a fragment, upper case variants and oversized links are refused and counted without their text; opening it while shown keeps the query
- **Done when:** green, plus an author gate: the author judges the tray icon beside Thyme's and Punchline's, opens its menu by mouse and by keyboard, and summons with a double tap of Right Command, then with a configured key chord, searches and focuses entirely by keyboard, then repeats with VoiceOver, judges the Thyme theme against Thyme itself, and switches to System and to a theme of their own.

### WE10: packaging, signing and documents

- **Work:**
  - signing per WD12
  - the daemon's LaunchAgent, and one LaunchAgent for each provider whose lifecycle tfii owns (WD2)
  - an installer that places the panel in an Applications folder, the native messaging manifests and every LaunchAgent, and enables login start, plus an uninstaller that removes all of them (WF15)
  - executable names chosen so each System Settings entry is recognisable, since bare executables are listed by file name (WF14)
  - troubleshooting documentation for grants: a grant recorded against an earlier signature stays switched on in System Settings but is refused, and is fixed by removing the entry and granting again; the uninstaller cannot remove grants for bare executables, so it tells the user to remove them with the minus button (WF14)
  - datum Part 2 documents for `shared/` and each product: README, TESTING, CHANGELOG, LICENSE (WD13), SECURITY, and PRIVACY (what is indexed, that nothing is stored, what each permission is for)
  - a contract document for the protocol owned by `shared/protocol`
- **Excluded:** distribution beyond the author's machines and WD14.
- **Assumptions to verify:** none left from Plan.
- **Tests first:**
  - the installer and uninstaller seen to fail on a planted bad path
  - the installer refuses to place the panel outside an Applications folder
  - a test that the daemon opens no network listener
  - a test that nothing under the user's folders gains Thing data after a session
- **Done when:** green, plus an author gate: after a reboot the double tap summons the panel without opening a terminal, and the success criteria in section 19 hold on the author's Mac.

### WE11: Windows window provider

- **Work:** section 9's Windows part in full: enumeration, event hooks, resync, publishing rule, focus, failure reasons and anchors (WD16).
- **Excluded:** undocumented APIs; anything needing elevation.
- **Assumptions to verify:** experiments 9 and 10; WD11; WD16.
- **Tests first:**
  - the provider passes the contract suite against the daemon double, with the Win32 layer behind a test double
  - the publishing rule excludes each window type experiment 9 found should be filtered
  - a burst of title changes publishes one update per coalescing interval
  - a refused foreground change and an elevated target each return a failed focus with that reason
- **Done when:** green, plus an author gate: on the author's Windows machine, windows from at least ten applications are found and focused, and a minimised window is restored.

### WE12: Windows search panel

- **Work:** section 13 in full on Windows, with both trigger forms (WD17, WD18).
- **Excluded:** workspace management of any kind.
- **Assumptions to verify:** experiment 12, which also chooses the default chord and decides whether the double tap is offered (WD18, resolved in revision 26); WD17.
- **Tests first:**
  - the same view model, detector, configuration, clash table and theme tests as WE9, against the Windows clash table and reading the same theme files
  - automated accessibility checks through UI Automation
  - token contrast checks for every text size
  - the tray icon's golden images from WE9 pass unchanged on Windows, and the notification area icon shows exactly the renderer's pixels
- **Done when:** green, plus an author gate: the author reaches the tray menu with Win+B and the arrow keys, and summons with the Windows default chord and with another configured chord, and with a double tap if experiment 12 has shown it works, searches and focuses entirely by keyboard, then repeats with Narrator, and judges the look.

### WE13: Windows packaging and documents

- **Work:** a per user installer and uninstaller for the daemon, the Windows provider, the CLI, the native host and its registry entries, and the panel, with login start and supervision per WD19, needing no administrator rights; the executables unsigned (WD20, revision 26); Windows sections in the Part 2 documents.
- **Excluded:** distribution beyond the author's machines.
- **Assumptions to verify:** experiment 13; WD19; WD20, decided for now as unsigned and revisited after experiments 9 to 13.
- **Tests first:**
  - the installer and uninstaller seen to fail on a planted bad path
  - the installer never requests elevation
  - the daemon opens no network listener on Windows
- **Done when:** green, plus an author gate: after a restart of the Windows machine the default trigger summons the panel, and the section 19 criteria hold there.

### WE14: drawn panel renderer and macOS presenter

- **Work:** section 13's drawn panel: the shared renderer crate and its C ABI, and the macOS presenter, input and accessibility inside the macOS panel app (WD21).
- **Excluded:** the Windows presenter (WE15); text selection and the mouse.
- **Assumptions to verify:** spike S2's numbers on the finished panel; that system font fallback through CoreText covers CJK, emoji and Arabic.
- **Tests first:**
  - golden images for every view model state, at 100% and 200%, for every built in theme, plus a planted colour change seen to fail
  - shaping and direction: Latin, Cyrillic, combining accents, CJK, emoji and Arabic titles each produce no missing glyph boxes
  - the layout reads every size from the theme's layout tokens
  - the renderer is total: any view model state and any valid theme renders, with bounded time and memory, under a property test and a fuzz target
  - the setting switches style at the next summon; a running screen reader forces the native panel with a notice
  - buffers are released on dismissal
  - the accessibility tree holds the field, count, list and selected row
- **Done when:** green, plus an author gate: the author uses the drawn panel by keyboard, types a dead key and a CJK word, judges it against Thyme and against the native panel, and runs the VoiceOver script from the Plan record.

### WE15: drawn panel on Windows

- **Work:** the Windows presenter, input and UI Automation exposure for the drawn panel inside the Windows panel app, reusing WE14's renderer unchanged (WD21).
- **Excluded:** text selection and the mouse.
- **Assumptions to verify:** experiment 15's policies allow a layered window and a Rust library loaded by the panel; system font fallback through DirectWrite.
- **Tests first:**
  - WE14's golden images pass unchanged on Windows
  - the presenter shows exactly the renderer's pixels
  - input method composition and `WM_CHAR` reach the query
  - the UI Automation tree holds the field, count, list and selected row
  - a running screen reader forces the native panel with a notice
- **Done when:** green, plus an author gate: the author uses the drawn panel on the Windows machine by keyboard and with Narrator, and judges it against the native Windows panel.

## 19. Success criteria and verification

tfii succeeds when each criterion below holds, verified as shown:

| Criterion | Verified by |
|---|---|
| A user can locate an existing Thing without knowing which application or window holds it | WE9 and WE12 author gates |
| A user can focus a Thing directly from results | WE7, WE8, WE9, WE11 and WE12 gates |
| New kinds of Thing join without modifying the core registry | A test provider with a new kind works end to end against the daemon with no core change, run in WE5 |
| External applications use the registry without duplicating providers | The CLI and panel use only the protocol, enforced by the WE1 dependency check |
| It stays responsive with hundreds or thousands of Things | WE4 benchmark at 5,000 Things |
| Background operation causes negligible disruption | Idle CPU and memory against Appendix A, measured in WE10 |
| Unavailable Things do not accumulate | WE3 tests |
| It stays useful with no external services or integrations | WE10 network listener test |

Plus the datum's reproduction report per phase, every phase Complete in `IMPLEMENTATION_LOG.md`, and the open decisions resolved or deferred with the author's agreement.

## 20. Later work

These join through the provider contract in section 5 and change none of this specification's contracts. Each gets its own phase plan, in the datum's form, when the author schedules it:

- providers for Safari (WD10), JetBrains IDEs, terminals, Finder, Neovim, and AI conversation and coding sessions
- code signature checks on peers (WD6)
- platforms other than macOS and Windows, such as Linux, each needing its own platform crate and providers, with the registry, search and protocol unchanged by WR12

## 21. Observability

The daemon and providers log structured lines and count, through the daemon:

- connections, by role
- refusals, by reason
- provider sessions started, and ended by reason (goodbye, unexpected end, or ended by the owning application)
- provider restarts, for providers whose lifecycle tfii owns: recognised as a new session after an unexpected end (WD2)
- session status changes with reason category
- live sessions per provider id
- Things per session (counts only)
- sessions and durable ids refused, by reason
- searches and their latency
- focus requests, by result and reason category
- association decisions, made or declined as ambiguous

The status of every provider, including degraded reasons, is visible through the providers operation.

**MUST NOT:** log titles, URLs, paths, metadata values or queries. The log records the provider, kind, counts and reason categories, which is enough to debug without becoming the activity history WR8 forbids.

## 22. Security and privacy

- **Trust boundaries:** every socket or pipe connection, every provider supplied value, the browser extension's messages to the native host, and the configuration file.
- **Permissions:** on macOS, Accessibility and nothing else (WR15). On Windows, no special permission, and never administrator rights or elevation, which follows WR15's intent that tfii asks for nothing beyond what finding and focusing need.
- **MUST:** Accessibility is held by the fewest executables that need it, each under its own identifier, and never by the daemon, which reads and focuses nothing itself. As designed, the holders are the window provider, to read and raise windows, and the panel, to observe the summon key. Experiment 3 confirmed the window provider holds it alone when it runs under its own LaunchAgent, and that launching it from the daemon would have attributed the grant to the daemon (WD2).
- Each provider can be disabled in configuration.
- **Data:** held in memory only; never written to disk; never logged; private windows excluded by default; exclusion rules for applications, kinds and URL hosts. Thing contents are never collected, only the metadata needed to find and focus them.
- **Telemetry:** none. Nothing about use leaves the machine.
- **Command execution:** none. The protocol has no operation that runs, opens or launches anything (WR1). tfii must never become a general purpose remote control.
- **Accepted risk, to be recorded in SECURITY.md in the author's words until WD6 hardening:** any process running as the same user can connect as a consumer and read the registry. That is the same exposure the user's own session already has, but it is stated plainly.

## Findings

| ID | Finding | Owner |
|---|---|---|
| WF1 | `kCGWindowName` is only populated with the Screen Recording privilege, so the window list cannot provide titles within WR15 | Section 9: titles come from the Accessibility API |
| WF2 | zsh, the default macOS shell, has a `where` builtin, so the earlier working executable name would have been shadowed in most users' shells | Resolved by the name tfii (WD1) |
| WF3 | The Front Buttons' specification deferred browser tab focusing to a later browser extension. On the Mac, The Front Buttons could instead consume tfii. That does not cover the Windows work machine | Noted for The Front Buttons; no action here |
| WF4 | Regular Firefox only keeps signed extensions installed | WD14 |
| WF5 | Some double taps are already taken: JetBrains IDEs use double Shift for Search Everywhere, macOS can use the globe key pressed twice for dictation, and recent macOS may offer either Command key pressed twice for Siri (unverified). Escape was rejected because the frontmost application acts on every press | The clash table (section 13), filled by experiment 7 |
| WF6 | Secure Keyboard Entry, which password fields and some terminal settings turn on, hides key presses from global monitors, and may hide modifier changes too, so the double tap may do nothing while it is active | Resolved by experiment 7: modifier changes still reach the monitor with it on, so the summon works; see WF16 for what it does hide |
| WF7 | The signing certificate is self signed, so it has no Apple team; WD12's "identifier and signing team" should name what experiment 4 shows the grant is keyed to | Resolved in WD12: the designated requirement is the identifier and the certificate's leaf hash |
| WF8 | Since macOS 14 a background process's activation request is not guaranteed to be honoured, and the window provider is a background process activating another application | Resolved for macOS 27.2.1 by experiment 2: activation from the provider as a launchd job worked every time; section 9 still reports a raise that does not activate |
| WF9 | No existing Swift generator keeps the schema's strictness (unknown fields, tagged unions, bounds) | Resolved by WD5: `shared/rust/tfii-swift-codegen` |
| WF10 | No tool found detects duplicated code across languages | Deviation DV1 in `shared/IMPLEMENTATION_DEVIATIONS.md` |
| WF11 | The section 7 table needed parent title matching, and its exact order could not follow from field weights | Resolved in section 7 and WE4 (revision 9) |
| WF12 | This specification's section 3 diagram, drawn with plus signs and hyphens, and the rule before the closing tagline are runs of hyphens that datum 0.8 does not exempt, so WE1's typography scan will fail on the specification itself | Resolved (revision 12): box drawing characters for the diagram, and the rule removed. Author request |
| WF13 | The Claude desktop application acts on a double tap of Option, and it is open on the author's Mac. Section 13 says configuration refuses a key in the clash table, which would refuse the default; whether it binds one side or both is not known | Resolved (revision 11): the default is Right Command, and the clash table warns rather than refuses |
| WF14 | Bare executables are listed under Accessibility by file path, with the code requirement recorded when first seen. A grant recorded against an earlier signature stays switched on in System Settings while tccd refuses it (`Failed to match existing code requirement`), and `tccutil reset` cannot remove such entries | WE10: executable names and troubleshooting documentation; section 9's degraded status covers the refusal |
| WF15 | An application outside an Applications folder cannot be granted Accessibility: tccd cannot resolve its bundle identifier, and System Settings silently lists nothing | Section 15 and WE10: the panel is installed in an Applications folder |
| WF16 | With Secure Keyboard Entry on, key presses other than modifiers appear not to reach the monitor, so the detector cannot see a letter typed between two taps, and a quick Option and letter chord typed twice could look like a double tap | Resolved (revision 12): accepted as a documented limitation, stated in section 13 and the panel's documentation. Author decision |
| WF17 | Windows restricts which process may set the foreground window, so a background provider's focus may be refused, as WF8 feared on macOS (general knowledge, unverified) | Section 9 reports a refused focus; experiment 10 |
| WF18 | User Interface Privilege Isolation stops a process without elevation from sending input to, or raising, an elevated process's windows, and may hide those keys from a low level hook (general knowledge, unverified) | Section 9 reports the failure; experiments 10 and 12 |
| WF19 | On many Windows keyboard layouts, including UK English, Right Alt is AltGr, used to type characters, so it may be a poor default summon key | WD18, experiment 12 |
| WF20 | Windows keyboards have no Command key; their nearest equivalent, the Windows key, opens the Start menu when tapped alone, and some newer keyboards replace Right Control with a Copilot key | WD18, experiment 12 |
| WF21 | The Windows target is a managed work machine. Its policies may refuse unsigned executables, extensions not from a store, per user native messaging hosts and scheduled tasks, and its endpoint security may report a low level keyboard hook as a keylogger. Whether installing tfii there is allowed is the author's to confirm with the machine's owners; tfii sends nothing off the machine (WR3) | Experiment 15 run on 13 December 2026, results held privately by the author; WD18, WD20 and WD22 decided on them (revision 26) |

## Appendix A: unverified values

| Value | Source needed | Verified |
|---|---|---|
| Field bounds: id, title, kind, metadata count and lengths, icon bytes, anchors | WE2, author | Yes: the values in `shared/protocol/tfii-protocol.schema.json`, accepted by the author on 12 December 2026 |
| Maximum message size | WE2 | Yes: 4 MiB, accepted by the author on 12 December 2026 |
| Maximum concurrent sessions per provider id | WE5, author | Yes: 8, accepted by the author on 13 December 2026 |
| Drawn panel: added binary size at most 2 MB, keystroke to screen under 16 milliseconds at the 99th percentile, buffers released while hidden | Spike S2, WE14, WE15 | No: spike S2 measured about 1 MB, 5.9 milliseconds at the 99th percentile, and 12 MB hidden with buffers released, on macOS only |
| Focus timeout | Experiment 2, WE5 | Yes: 2 seconds, accepted by the author on 13 December 2026 |
| Search latency target (GUIDANCE starting point: 95th percentile under 20 milliseconds at 5,000 Things) | Experiment 6 | No |
| Idle CPU and memory targets | Experiment 6, author | No |
| Socket directory and file path | WE5 | Yes: `$HOME/Library/Application Support/tfii/socket/tfiid.sock`, accepted by the author on 13 December 2026 |
| Accessibility coverage of windows on other Spaces, full screen and minimised | Experiments 1 and 2 | Yes, macOS 27.2.1: all three are listed and raised |
| Which executable a permission grant attaches to when a provider is launched by the daemon or by its own LaunchAgent, and whether grants persist across rebuilds | Experiments 3 and 4 | Yes: the daemon when it launches the provider; the provider under its own job; grants survive rebuilds |
| Title change coalescing interval | WE7 | No |
| Native messaging manifest locations for each browser on macOS | Plan reading | No |
| Whether focusing a tab from an extension brings the browser to the front | Experiment 5 | No |
| Minimum macOS version | WD11 | No |
| Hot pink token value and contrast ratios | WE9 | No |
| A key chord registered as a system hot key needs no permission and is not also delivered to the frontmost application (section 13) | Experiment 8 | Yes, macOS 27.2.1, for a chord nothing else binds; a chord bound elsewhere fires both |
| Default double tap interval | Experiment 7 | Yes: 350 milliseconds, from the author's measured 110 to 280 |
| A global event monitor for key and modifier events needs only Accessibility, not Input Monitoring (section 13; WR15 depends on it) | Apple's documentation on global event monitors, experiment 7 | Yes, macOS 27.2.1, by experiment 7 |
| Windows: window enumeration coverage and the publishing rule | Experiment 9 | No |
| Windows: focus from a background process, minimised, other virtual desktop, elevated | Experiment 10 | No |
| Windows: pipe name and security descriptor | WD15, experiment 11, WE5 | No |
| Windows: a low level keyboard hook needs no permission or elevation, and what it misses | Experiment 12 | No |
| Windows: hot key registration reports a chord already held | Experiment 12 | No |
| Windows: default summon trigger, clash table and interval | WD18, experiment 12 | No: WD18 decided on 13 December 2026 that the default is a key chord; which chord, the clash table and the interval wait on experiment 12 |
| Windows: per user scheduled task restarts a killed process without administrator rights | Experiment 13 | No |
| Windows work machine: which of unsigned executables, store free extensions, per user native messaging hosts, scheduled tasks and low level keyboard hooks its policies allow, and what endpoint security reports | Experiment 15 | Run on 13 December 2026; results held privately by the author, and not recorded here. WD18, WD20 and WD22 were decided on them |
| Native messaging host registration on Windows for Edge, Chrome and Firefox | Plan reading, experiment 14 | No |
| What each browser's tab strip exposes through the Accessibility API and UI Automation, private window detection, change notifications, and the cost in the browser | Experiments 16 and 17, WD22 | No longer needed: WD22 chose the extension bridge on 13 December 2026, and the accessibility tab source is not built. Experiment 16 is in the Plan record; experiment 17 was run on 13 December 2026, its results held privately by the author |
| Minimum Windows version | WD11 | No |
| Crate, generator and toolchain versions | Plan, datum 0.13 | No |
| Reference implementations exist at the exact paths in the datum | Plan | No |

**The fuck is it?**

If it's already open, you should be able to find it.
