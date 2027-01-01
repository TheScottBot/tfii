# The fuck is it? Specification

Short name: tfii, which is also the executable name
Platform: macOS and Windows (Windows from revision 13)
Implementation language: Rust for the core, with other languages where a product requires them (section 3)
Status: Draft
Applies: Engineering datum version 3.1, 1 January 2027 (version 2 until revision 57)
Optional modules applied: Module B. Several products implement one contract (the tfii protocol) and share code: the daemon, the macOS window provider, the command line interface, the search panel, and the browser bridge. Module A is not applied, because Rust is memory safe; the project instead confines `unsafe` to the platform crates and forbids it everywhere else (section 3).
Implementation log: `IMPLEMENTATION_LOG.md`
Deviation records: `IMPLEMENTATION_DEVIATIONS.md`, one per product directory and one under `shared/`
Identifiers: rules WR1 to WR15, phases WE1 to WE15, decisions WD1 to WD24, findings WF1 onward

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
| 61 | 1 January 2027 | The browser extension's options page has the Thyme theme's look, its glow included: one shadow, where it drew two (section 10) | The two made the page brighter at its edges than everything else with the theme (the theme's finding TF3). Author decision to match the theme |
| 60 | 1 January 2027 | The Thyme theme comes from its own repository, release 1.1.0, kept unchanged and held to the release's digest (section 13). Every value is as it was | The theme now has a repository that every punkdev tool takes it from, and its specification asks each to name the version it uses and check its copy |
| 59 | 1 January 2027 | What a Return, a second Return and a dismissal do around a focus, and what a Return does before its results are there (section 13); how a closed output affects the command line's exit codes (section 12); when the browser bridge reports itself degraded, and for how long (section 10); which unread windows a window provider reports through status, and which it only logs (section 9); a focus's time runs from when the request reaches the provider (section 9); the panel stores only the setting chosen (section 15); a query of only format characters is an empty one (section 7). WF26 | The specification was held against the software. It left these unsaid, and the software failed eight of its rules there |
| 58 | 1 January 2027 | The macOS icon's tooltip stays beside the icon and goes as any tooltip does: bringing the icon up to date never moves it (section 13, WE9) | Every look at the providers set the tooltip again, and macOS moves a showing tooltip to the pointer each time it is set, so it followed the pointer around the screen |
| 57 | 1 January 2027 | The specification moves from version 2 of the engineering datum to 3.1. It says which implementation details it holds and why, and the libraries that shape the drawn panel's text are no longer named in section 13. Miri and the fuzz targets run on every push to `main` and every pull request, not once a night, and no push's run gives way to a later one; every rule of the git hooks is tested in throwaway repositories (WE1). Installing with Homebrew, published with v0.3.1, and the certificate releases are signed with are written down (section 15, WD12, WD24, WE10, WF25) | Author decision to move to 3.1 and meet it |
| 56 | 31 December 2026 | The minimum macOS is 15, down from 27.2: the oldest version the panel compiles for unchanged, and the oldest Homebrew supports. CI tests on macOS 15 and 26 and starts the built release there. What needs a person at the screen is still verified on 27.2.1 and later only (WD11, Appendix A) | A download reached only people on the newest macOS. Author decision |
| 55 | 30 December 2026 | On macOS the panel explains the permission in a window of its own before macOS's warnings, once by itself and then from its menu, and its button opens one fixed page of System Settings: the one exception to WR1 (sections 3, 13 and 22) | From macOS 27.3 several red warnings, the same for any application, come before the grant, and nothing said beforehand what they mean, where to click or what tfii does. Opening the page at the person's own click was agreed |
| 54 | 30 December 2026 | From macOS 27.3 the panel needs no permission. On every version it watches modifier changes alone and reads macOS's count of keys pressed. Before 27.3 the double tap still needs Accessibility, and the panel still watches the grant and says when it is missing (sections 13, 15, 17 and 22, WD9, WD11, WF15, WF16, Appendix A) | From macOS 27.3 five warnings stand before the grant. On 27.3.1 a test app allowed nothing received every modifier change made in other applications, and the count rose with each key |
| 53 | 30 December 2026 | On macOS a refusal by one application is that application's alone: the others work in full, the refused one is listed once by its name and brought to the front when focused, and the status says how many are refused. The window provider's LaunchAgent has it ask macOS for the permission once a run, when it has none (sections 9 and 22, WE7) | From macOS 27.3 a person may choose applications one at a time, each allowed until the next day at first. The provider took the first refusal as the loss of everything and would have shown nothing |
| 52 | 30 December 2026 | The replacement window is shared by all the sessions of a provider id, one after another or at once (section 11; `shared/protocol/TRANSPORT.md`, sections 5 and 6) | A provider that reconnected, or several sessions taking turns, had the whole window each time and could hold more than a bound nearly always |
| 51 | 30 December 2026 | On macOS a daemon signed with a certificate accepts a provider only from the program tfii signs for that provider id, and a native host signed with one runs only for a browser signed by its vendor, Edge, Chrome, Firefox or one added when it was built (sections 3, 10, 11 and 20, WD6; `shared/protocol/TRANSPORT.md`, sections 2, 3, 5 and 7). A build without a certificate checks the user alone, as before, and says so. Consumers are not checked | Any program of the user could give a provider's id and publish false tabs and windows. The owner asked that Firefox be only ever Firefox |
| 50 | 30 December 2026 | What is truly held may reach twice each bound, accepted, and a session may hold more than a bound only while it replaces its Things: it has 2 seconds for that, starting again gives no more, and past it the session is ended (section 11; `shared/protocol/TRANSPORT.md`, sections 3, 5 and 6) | A provider that never finished a snapshot could hold twice a bound for as long as it liked |
| 49 | 30 December 2026 | A build may sign with a certificate made for tfii on the Mac it is built on (WD12) | The named certificate is on one Mac only, and an ad hoc build loses its Accessibility grant at every rebuild |
| 48 | 30 December 2026 | The browser extension's options page offers how much of an included tab is sent: everything, the default, its title and site, or its title alone; the choice is held in the extension's storage only (sections 10 and 15) | Any program of the same user can read what is sent, and some would rather send less than leave whole sites out |
| 47 | 29 December 2026 | The browser extension holds excluded hosts and the private window choice in its own storage, set on its options page; the configuration file can only leave out more, and private windows need both (sections 10, 15 and 22) | Any program of the same user can change the file or stand in for the native host, and could so undo every exclusion |
| 46 | 29 December 2026 | The browser bridge sends a URL without its query and fragment, fixed in the extension; a tab is no longer found by text there (section 10) | They hold searches and sign in tokens, and any program of the same user can read what is sent |
| 45 | 29 December 2026 | Section 22 and SECURITY.md say plainly what tfii does not protect against today; code signature checks (WD6) are no longer described as the answer, and the options are being weighed | A plan for the checks found that any program can still read the list through the command line, and that on macOS a socket cannot prove which program wrote to it |
| 44 | 29 December 2026 | The accepted risk in section 22 says what a connected process gains on macOS | It said a process gained nothing new, but window titles otherwise need a permission |
| 43 | 29 December 2026 | The daemon holds a place, 500 Things and 4 MiB for the window provider, bounds what unfinished snapshots hold and how many subscriptions carry a query, and enables only its own platform's window provider; macOS clients refuse another user's socket; with a refused configuration and no last good one the browser bridge reports nothing (sections 11 and 15, TRANSPORT.md sections 2 to 6) | A security review: the bounds could be passed by restarting a snapshot, browsers could fill every place, and a first configuration with a mistake reported the sites it meant to exclude |
| 42 | 29 December 2026 | On Windows the daemon's pipe names the user as its owner, and a client checks the pipe's owner as well as the user of its server's process (section 11, WD15) | A process id can come to mean another process once the server has ended, and then the check of the process alone would pass |
| 41 | 29 December 2026 | The window providers publish a browser's window without its title, as `Firefox window`, and the browser bridge alone supplies page titles (sections 9, 10 and 22) | A browser titles its window after the page in front, and nothing on the window tells a private one or an excluded host from any other |
| 40 | 29 December 2026 | On macOS every executable is signed with the hardened runtime and no entitlements, and the installer refuses one that is not (WD12, section 22) | Without it, any program of the same user can load its own code into the holders of the Accessibility grant |
| 39 | 28 December 2026 | The drawn panel draws a character from the first font that can draw it, not the first that has it, and counts one that none can (section 13) | On macOS 27 PingFang has every Chinese character and only outlines the renderer cannot read, so text was blank and nothing said so |
| 38 | 28 December 2026 | The drawn panel's text is shaped with `harfrust`, in place of `rustybuzz` (section 13) | `rustybuzz` is archived, and panics on some damaged fonts; `harfrust` is HarfBuzz's own port to Rust, and is maintained |
| 37 | 26 December 2026 | The browser bridge's native host waits for the daemon as revision 35's provider does, in place of ending when there is none: it sends the extension its settings, holds the extension's hello, and connects when the daemon is listening. It waits until the browser closes the port, with no bound of its own, and logs no wait. The extension is unchanged and closes the port after 10 seconds without a welcome, so after a longer absence its own timer still decides, up to 60 seconds. On macOS the host is told when the configuration file changes, in place of reading it every second. Windows keeps its bounded tries and its look each second. Built by T48; the messages are unchanged (`shared/protocol/TRANSPORT.md`, section 3) | Revision 35's goal, waiting for the thing itself and not for arbitrary times, carried to the browser bridge |
| 36 | 25 December 2026 | The macOS panel waits for the daemon as revision 35's provider does, in place of trying again after 1 to 30 seconds: it watches the socket's directory and connects when the daemon is listening. It waits without a bound, with a slow look every 30 seconds behind the watch, and logs an absence once for each reason, from the first slow look that finds no daemon. The growing delays stay for a daemon that is there but drops the connection or refuses the hello; a new daemon ends such a wait early, at most once a second. A refused socket path is not tried again on a timer. Built by T46; the messages and the Windows panel are unchanged (`shared/protocol/TRANSPORT.md`, section 3) | Author request of 25 December 2026: the panel's reconnect fixed the same way as the provider's |
| 35 | 25 December 2026 | On macOS a provider that starts before the daemon is woken when the daemon is ready, in place of trying again on a timer, and a wait that ends connected is not logged. The daemon makes its socket as `tfiid.new`, listening, then renames it to `tfiid.sock`, so the name appears only once a connect succeeds. A slow look and the 30 second bound stay behind this. Windows says nothing when a named pipe is created, so it keeps its bounded tries. Built by T41; the messages are unchanged (`shared/protocol/TRANSPORT.md`, sections 1 and 3) | Author decision of 25 December 2026: waiting for the process, not for arbitrary times, is the goal, and a normal start must not fill the log with errors that mean nothing |
| 34 | 25 December 2026 | The native panel has a processor ceiling: 3% of one core at full clock, in a release build, while an arrow key is held at 30 a second, while typing at 10 a second and while Things change at 10 a second. It is held by budgets in instructions, since macOS runs light work at a low clock, where the same work reads as a higher percentage. Built by T39; the protocol, the extension and the drawn panel are unchanged (section 13, Appendix A; `products/tfii-panel/TESTING.md`) | Author decision of 25 December 2026: 20% seen while moving through the results was too high even for a moment, and 3% is acceptable. Counting the 3% at full clock was accepted on the same day, knowing that a held arrow key then reads 7 to 9% in Activity Monitor, about what a plain AppKit list of three lines a row reads doing the same (8%) |
| 33 | 25 December 2026 | A result row is as tall as its own lines, with one equal gap between any two rows, in place of one height for all: a row of two lines is the theme's `row_pitch` high, and one with a neighbours' line one detail line more. `visible_rows` is how many rows of three lines the list has room for, and no row is shown cut off from the top. The built in themes' `row_pitch` is 60.5 (Thyme) and 53 (System), from 46.5 and 40, and their `visible_rows` 5, from 6. No token is added, so user themes keep working. Built by T37; the protocol and the extension are unchanged (section 13; `shared/theme/README.md`) | Author's report of 25 December 2026: a row of two lines floated in the room left for a third while browser tabs nearly touched, so the gaps between rows looked uneven |
| 32 | 25 December 2026 | A browser tab's neighbours get a line of their own in the panels, under the detail line: `Firefox · Browser tab 24 of 52`, then `← Icons: The Front Buttons · → Your Repositories`. The daemon still answers one context line; the place is written `24 of 52` again, and the 64 character aim covers the neighbours' part alone. Every row is one detail line taller than the theme's `row_pitch`, two line rows are centred in it, and the built in themes show 6 rows in place of 8. Built by T33; the protocol and the extension are unchanged (sections 7 and 13; `shared/theme/README.md`) | Author decision of 25 December 2026, after using revision 31's single line: its titles were cut too short to be useful. Fewer rows showing at once is accepted |
| 31 | 24 December 2026 | A positioned Thing's context line is shorter: `Firefox · Browser tab 24/52 · ← Icons: The Fr… · → Your Reposit…`. The place is written `24/52`, the neighbours are marked `←` and `→` in place of `left:` and `right:`, and the line aims at 64 characters, the neighbours' titles sharing what the rest leaves, at least 8 each. The panels' spoken labels read the arrows as `left:` and `right:`, and the panels put an unseen left-to-right mark before each arrow they show, so right to left titles keep their sides. Built by T32; the protocol and the extension are unchanged (section 7) | Author decision of 24 December 2026, one shorter line rather than a second line: the macOS panel shows about 66 characters of the line, so the right neighbour's title was cut off |
| 30 | 24 December 2026 | A positioned Thing's context line also gives its place among its siblings, after the kind's label and before the neighbours: `Firefox · Browser tab 25 of 63 · left: Icons: The Front Buttons · right: Your Repositories`. The place is the rank, from 1, among the siblings the daemon holds, out of how many it holds, never the raw `position`; a Thing with no siblings shows none. Built by T31; the protocol, the extension and the panels are unchanged (section 7) | Author decision of 24 December 2026: two tabs with the same title and the same neighbours could not be told apart. Raw positions have gaps where a private or excluded tab was withheld, so showing them would show that a hidden tab exists |
| 29 | 19 December 2026 | An author approved additive change to the Thing frozen in revision 23: an optional `position`, the Thing's place among the Things with the same parent from the same provider session, lower first, gaps allowed, the schema's new `Position` (0 to 9,007,199,254,740,991), in protocol version 0.3, built by T30. The browser bridge sends each tab's index in its window as its position. A positioned Thing's context line names the application, the kind's label and its nearest neighbours, `left:` and `right:`, in place of its parents; the panels show the daemon's line without putting the kind and application in front of it again (sections 4, 7 and 10; `shared/protocol`). The Firefox extension declares `browsingActivity` as data it collects and needs Firefox 140 or later (section 10) | Author decision of 19 December 2026, option C of four mockups: a Firefox tab's line read `browser.tab, Firefox, Firefox · Add-ons Manager · Browser tab`, repeating the kind and application and naming the window, whose title is only its active tab's, so tabs with one title could not be told apart; and the author's decision of the same day to declare `browsingActivity`, after Mozilla's add-on hub warned that `data_collection_permissions` was missing and will be required for new versions |
| 28 | 15 December 2026 | WD15 decided as proposed: the pipe name `\\.\pipe\tfii-<user SID>-<session id>`, the start failure `pipe_name_taken`, the client failure `server_user_mismatch`, the client's check of the server's user, and the Windows meanings of `user_unknown` and `daemon_already_listening`; every Windows value in `shared/protocol/TRANSPORT.md` is accepted. WD16 decided as proposed: section 9's Windows publishing rule, its provisional cases staying provisional until the rerun of experiment 9 (E3). WD19 decided as proposed: the daemon supervises the Windows window provider, and the logon task carries a repetition trigger with `MultipleInstances` `IgnoreNew` and no execution time limit (`PT0S`), its behaviour still to be confirmed by the rerun of experiment 13. WD23 decided, option (a): an optional process id for each session in the `providers` result, so the consumer in front lends the foreground to the window provider's process alone; an author approved additive change to the contracts frozen in revision 23, built by T23 (schema, generated Rust and Swift, daemon, command line and panel). WD20 revisited after experiments 9 to 13 and kept: unsigned for now. Appendix A values accepted: a resync every 5 seconds while the panel is open and every 30 seconds otherwise, 30 seconds applying until a provider can be told the panel is open; a focus confirmation wait of 300 milliseconds; a repetition interval of 5 minutes; a supervisor backoff from 1 second, doubling to at most 60 seconds (sections 4, 9, 11, 15 and 16, WD2, WD15, WD16, WD19, WD20, WD23, WE5, WE6, WE11, WE12, WE13, WF17, WF23, Appendix A; `shared/protocol/TRANSPORT.md`) | Author decisions of 15 December 2026, on every point revision 27 left awaiting the author |
| 27 | 15 December 2026 | WD15 proposed, awaiting the author: a per user, per session named pipe with a protected security descriptor naming only the user, remote clients refused, the first instance flag, the peer's user read from its process token, access denied at creation read as the name already held, and clients connecting at identification level and refusing a server that is not their own user. WD16 proposed, awaiting the author: Win32 enumeration and WinEvent hooks, no UI Automation, with section 9's Windows publishing rule written out, close to Alt+Tab's, and re-evaluated on every event with a periodic resync. Focus on Windows: a windowless provider cannot take the foreground, so the consumer in front lends it (WD23, awaiting the author, since the recommended option adds a field), and a focus succeeds only if the target is then the foreground window and not minimised. WD18 decided: the default trigger is Ctrl+Alt+Space, the double tap opt in is Right Shift, and a chord already registered is refused at registration. WD19 proposed anew, awaiting the author: the logon task starts the daemon only, the daemon supervises the window provider, and the daemon's own recovery is a repetition trigger on the task. Search ignores invisible format characters, on both platforms. Reruns listed for E3. Findings WF22 to WF24 added; WF17 confirmed (sections 3, 7, 9, 11, 13, 15, 16 and 17, WE4, WE5, WE6, WE11, WE12, WE13, Appendix A; `shared/protocol/TRANSPORT.md`) | Experiments 9 to 13, run on the author's Windows machine on 15 December 2026, whose results the author keeps privately. WD15, WD16 and WD19 proposed as the evaluation of those experiments recommends, awaiting the author; WD18's chord and opt in key are author decisions of 15 December 2026; search's handling of invisible characters is built by a follow up item |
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
- the engineering datum, version 2 (version 3.1 was read in full on 1 January 2027, for revision 57)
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

## Implementation details held here, and why

The datum keeps out of a specification what would no longer be true if the software were written again in another language, unless a reason is given. These are held, for these reasons:

| Detail | Where | Why it is here |
|---|---|---|
| The language and toolkit of each part | Section 3, section 13, WD3, WD17 | Each is an author decision that a requirement rests on: a small footprint for a daemon that never stops (WR6), and native controls with full screen reader support (section 13) |
| The repository's layout and crate names | Section 3 | The unsafe list, the purity of the registry and search, and the rule that no product depends on another are stated and enforced by path |
| The platform calls by name | Sections 9 to 13 and 15 | Which call is made decides whether a permission is needed (WR15), what is seen of other applications, and whether a result can be believed |
| Versions of operating systems, browsers and the protocol | Throughout | They say what is supported and where behaviour differs |
| Libraries, generators and tools | The revision record, section 16, section 17 and WE1 | They record a decision, its alternatives and its reason, or the work of a phase |

The versions of languages, libraries and build tools are in the build files, and the evidence for choosing them in the evaluation records.

## 1. Overview

The fuck is it? is a local system utility for discovering, searching and focusing things that are already open on a computer.

Desktop environments are good at finding installed applications and files, and poor at finding the things a user is actively working with. An open browser tab, an IDE project, an editor tab, a terminal session and an open document are each meaningful on their own, but reaching one usually means going through its owning application first.

tfii keeps a unified, searchable registry of these open things. The user can locate and focus any of them without knowing which application, window or workspace holds it.

## 2. Principles

Settled by the author.

| ID | Rule |
|---|---|
| WR1 | **MUST NOT:** launch applications, open files or create tabs, including as a fallback when a search finds nothing. Discovery, not creation. The one exception is the page of System Settings that the panel opens at a press of its button (section 13, The permission window; revision 55). |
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
shared/rust/tfii-csharp-codegen/ the generator of strict C# types from the schema, for the Windows panel (WD17)
shared/rust/tfii-drawn-panel/    the drawn panel's pure renderer and model: theme, layout, text and pixels; no platform code (WD21)
shared/rust/tfii-drawn-panel-ffi/ the C ABI over the renderer and the tray icon, linked into both panel apps (WD21); also the lending decision and the displayable text rule, which the Windows panel's C# reaches here rather than copying (section 9; T12)
shared/rust/tfii-tray-icon/      the tray icon drawn into a pixel buffer from the theme; pure
shared/rust/tfii-displayable-text/ the one rule for showing provider text: the invisible characters removed, and the blank title test; pure
shared/rust/tfii-program-identity/ which program a process is, as macOS and its signature say, for the daemon and the native host (sections 10 and 11, WD6)
shared/theme/                    the theme format and the built in themes, read by every panel
shared/experiments/windows/      the Windows experiment kit for experiments 9 to 13, 15 and 17 (PowerShell, with a C# probe compiled on the machine)
products/tfiid/                  the daemon
  crates/registry/               store, identity, lifecycle, associator, change feed; pure
  crates/search/                 index, matcher, query grammar, ranking, context; pure
  crates/ipc/                    socket server, peer checks, sessions; no supervision (WD2)
  src/                           composition root; on Windows also the window provider's supervisor (WD19)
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
- **MUST:** `unsafe` appears only in an explicit list of platform code. Each block carries a comment explaining why it is sound (datum 0.6). A CI check enforces the list. As designed, the list holds `products/provider-macos-windows`, `products/provider-win32-windows` and `shared/rust/tfii-drawn-panel-ffi` (WD21), and `shared/rust/tfii-foreground-lending/src/win32.rs`, the one `AllowSetForegroundWindow` call a consumer makes to lend the foreground to the Thing's own provider (section 9, WD23; T23); and, for the Windows named pipe (WD15; T24), `shared/rust/tfii-client/src/win32/` (the client's connection at the identification level and its check of the server's user), `products/tfiid/crates/ipc/src/win32/` (the daemon's pipe security descriptor, the peer's process id and token user) and `products/tfiid/crates/ipc/tests/win32_support/` (the Windows transport tests' token and descriptor reads), accepted by the author on 15 December 2026; and `shared/rust/tfii-program-identity/src/macos/calls.rs`, the calls to macOS that say who signed a program, which program a process runs and which one started it, for which no crate has a safe interface (sections 10 and 11; T78). Any other entry is added when first needed with its reason recorded.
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

The core never needs to understand how a kind of Thing works. The schema is owned by `shared/protocol` and was frozen by the author at WE5 on 13 December 2026 (datum 0.11, revision 23). Revision 28 makes one author approved additive change to the frozen contracts, outside the Thing: an optional process id for each session in the `providers` result (WD23, section 11), with a new minor protocol version, built by T23: the session's `process_id`, the schema's existing `ProcessId` (0 to 4,294,967,295), in protocol version 0.2. Revision 29 makes a second, approved by the author on 19 December 2026, this time to the Thing: an optional `position` (see Fields), in protocol version 0.3, built by T30. A peer that negotiated an earlier minor version is never sent it, and an older peer that leaves it out keeps working.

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
| `position` | No | Its place among the Things with the same parent from the same provider session, lower first, such as a browser tab's index in its window. Gaps are allowed, so a sibling the provider does not report, such as a private tab, leaves one. Equal positions are allowed and ordered by id. The core compares positions and never interprets them (revision 29, protocol 0.3) | 0 to 9,007,199,254,740,991, the largest integer every JSON reader holds exactly, as the schema's other unbounded counts and ids are |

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
- **MUST:** matching ignores invisible format characters, those of Unicode general category Cf (such as the zero width space, the joiners, the direction marks and the byte order mark), in every searched field and in the query, on both platforms, so a title carrying one still matches the word as the user types it. The Thing keeps its title as the provider wrote it; only the matcher's view of it changes. Experiment 9 found a browser writing U+200B into every one of its window titles (WF22). They are ignored before the query is read, so they never separate words or hide a filter's name, and a query of nothing else is an empty one. The bound on a query's length counts them, since it is checked before anything reads the text.
- **MUST:** a single query grammar, parsed by the daemon, supports free text plus filters by kind, application and provider (field names fixed in WE4). Consumers pass the raw text.
- **MUST:** each result carries a context line built by the daemon from the Thing's parents, application and kind, enough to tell similarly named Things apart.
- **MUST:** for a Thing with a `position` and a parent, the context line is instead the application, the kind's label followed by the Thing's place among its siblings (`25 of 63`, revisions 30 and 32), `←` and the title of the sibling with the nearest lower position, and `→` and the title of the sibling with the nearest higher position, joined by ` · ` (revisions 29, 31 and 32). Siblings are the Things the daemon holds with the same parent from the same provider session that have a position; equal positions are ordered by id. A side with no sibling, or whose sibling's title is blank, is left out. The siblings' part of the line, from its first arrow to its end, is at most 64 characters: the titles share what the arrows and the separator between them leave, half each, with what one does not need going to the other. A title over its share is cut with an ellipsis, counted in its length and with no space before it. Each title keeps at least 8 characters. The application, label and place take nothing from that part and are never cut. The parents' titles are left out of such a line. A Thing without a position keeps the line above exactly. Only Things the daemon holds can be named, so an excluded or private tab, which never reaches it, is passed over for the nearest one shown. The place is the Thing's rank, from 1, among those siblings in that order, out of how many the daemon holds, so it is counted per parent: per browser window for a tab. It is never the raw `position`, whose gaps, like a total that counted withheld tabs, would show that a hidden tab exists; the numbers may therefore differ from the browser's own count when tabs are hidden. A sibling with a blank title is counted though not named, a collapsed generic Thing is not counted, and a Thing with no siblings shows no place. The line is built from the registry as it is at search time, so a neighbour renamed, added, moved or removed shows in the next search.
- **MUST:** a panel shows the daemon's context line as given, with the unavailable reason after it, under the Thing's title. For a Thing with a `position` it splits the line at the first ` · ← ` or ` · → `, whichever comes first: what stands before it, with the unavailable reason, is the detail line, and the siblings' part, from its arrow, is a line of its own under that (revision 32). The line of a Thing without a position is never split, as an arrow in it can only come from a title. A panel never puts the kind's label and the application's name in front of it again; it names them itself only when the line is empty. After the displayable text rule it puts a left-to-right mark, U+200E, before each of those arrows, the one that begins the siblings' line included, and nowhere else, so titles written from right to left stay on their own sides and never turn the line round; the mark is not seen. What a screen reader is given stays one text, and reads the separators as pauses and those arrows as `left:` and `right:`, without the mark (revision 31).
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
| StopBath / Milestones | Firefox · Browser tab 2 of 3 · ← Releases · → Changelog |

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
- **MUST:** on both platforms, a known browser's window is published under its application's name and the word window, such as `Firefox window`, with no title among its anchors, whether or not the browser bridge is installed (revision 41). Its title is the page in front, and nothing on the window tells a private one, or a page of an excluded host, from any other. The browsers are a list in each provider; one not listed is published with its titles. On Windows a web page installed as an app runs as its browser's executable, so it too is published under the browser's name.
- **MUST:** focusing activates the owning application, unminimises the window if needed (allowed under WR7, because focusing requires it), and raises it.
- **MUST:** a missing Accessibility permission puts the provider in degraded status, visible in the panel and in the CLI's providers command. It never fails silently (datum 0.15).
- **MUST:** on both platforms, an application whose windows cannot be listed because it cannot be read puts the provider in degraded status, saying how many there are and never which. On macOS that is one that has answered no read since it was first seen and still does not at the next resync, so one that is only starting is not reported. An application read before that stops answering keeps its windows as last read, so none goes missing: that is counted in the log alone, and is not a degraded status. On Windows it is a program whose application Windows does not let the provider read, looked at when the provider starts and at each resync. The status is healthy again once each has been read or has gone.
- **MUST:** from macOS 27.3, which calls the permission System & App Protection Override, a person may allow applications one at a time, and an application can be gained or lost at any moment. While the process is trusted for any, a refusal is that application's alone (revision 53). The others work in full. The refused one is published as one Thing titled with the application's name and nothing else, never a window's title, with no title or frame among its anchors, and focusing it activates the application, which needs no permission; if it has quit, it is not found. This is an exception to publishing only windows: the application is running, so it is a present Thing (WR8, WR9) and nothing is launched (WR1), and bringing it forward is what its name promises, so nothing is substituted (WR11). At each resync the provider asks macOS about each refused application, never remembering an answer, and reads it again once it is allowed. The status is degraded with the reason `permission_missing` and a detail that gives the number refused; no name of a refused application is sent in it or logged. Before macOS 27.3 there is no choosing, and a refusal is the loss of the whole permission.
- **MUST:** the provider asks macOS for the permission only when started with `--ask-for-permission`, which only its installed LaunchAgent passes, only with no permission at all, only once it has met the daemon, and once a run (revision 53). Asking lists it in System Settings, so nobody has to find its file.
- **MUST NOT:** use private window server APIs, such as those for switching Spaces. Behaviour with Spaces and full screen windows is whatever the public APIs give. Experiment 2 recorded it: activating the application and raising the window brings forward a minimised window, a window on another Space and a full screen window, macOS moves to the window's Space, and the application takes typing at once.
- **MUST:** a raise whose application does not become active is reported as a failed focus with that reason, never assumed to have worked (WF8).


### Windows

Experiments 9 and 10 were run on 15 December 2026, their results held privately by the author; WD16 was proposed on them in revision 27 and decided as proposed by the author on 15 December 2026 (revision 28). The parts of this section that rest on cases those runs did not exercise are provisional: another virtual desktop, a visible Store application, a JetBrains IDE (whose Java frames and many owned tool windows are the case most likely to break the publishing rule, and which experiment 9 did not open and the reruns do not yet include), an elevated target with foreground rights, and the lent foreground right itself, on which every focus rule below rests. All but the JetBrains IDE wait on the reruns in section 17.

- **MUST:** it lists top level windows with `EnumWindows` and reads their titles, styles, owners and state through public Win32 calls, and watches them through out of context WinEvent hooks (WD16). It needs no permission or elevation: experiment 9 read the title of every window it tried, an elevated application's included. It does not use UI Automation.
- **MUST:** it publishes a window only when all of these hold, a rule close to the one Alt+Tab follows:
  - it is visible (`IsWindowVisible`);
  - it is not a child window (`WS_CHILD`);
  - its title shows something by the shared blank title test, `shows_anything` in `shared/rust/tfii-displayable-text`, which the macOS provider also uses: the same test, with the same characters, as on macOS;
  - it is not a tool window (`WS_EX_TOOLWINDOW`), not owned by another window (`GetWindow` with `GW_OWNER`), and not a window that is never activated (`WS_EX_NOACTIVATE`), unless it has `WS_EX_APPWINDOW`, which overrides all three;
  - its rectangle is not empty, unless it is minimised (`IsIconic`); a minimised window reports a small rectangle, not an empty one, and is published;
  - it is not cloaked (`DWMWA_CLOAKED` is zero), unless it is cloaked by the shell and `IVirtualDesktopManager` reports it on another virtual desktop. When that query fails, which experiment 9 saw for some visible windows, the window is treated as not on another desktop. This part is provisional until the rerun of experiment 9 on another virtual desktop;
  - it is not one of tfii's own windows.
- **MUST:** a Store application's frame window (`ApplicationFrameWindow`) is judged by the rule above, but its Thing's application is the process of the hosted core window (`Windows.UI.Core.CoreWindow`, a child of the frame, found with `EnumChildWindows`), not the frame host. Provisional until the rerun of experiment 9 with a visible Store application.
- **MUST:** an elevated application's window is published like any other. The provider records internally that it is elevated, so a failed focus can say why.
- **MUST:** it adds or re-evaluates a window on create, show, uncloak, name change, minimise end and foreground events, and re-evaluates or removes it on destroy, hide, cloak and minimise start. It re-evaluates the whole rule on every event, never trusting the event's kind, because a window often gains its title or loses its cloak after it is created; a foreground event for a window it does not know is a cue to evaluate that window. In experiment 9 every change of title, visibility, minimised state, cloaking and foreground seen by polling had a matching event.
- **MUST:** it coalesces changes as the macOS provider does, and keeps a periodic resync (Appendix A: every 5 seconds while the panel is open and every 30 seconds otherwise; until the provider can be told the panel is open, every 30 seconds), because the create and destroy events experiment 9 counted did not account for every short lived window it polled.
- **MUST:** focusing follows the foreground rule below, and a focus that does not take is reported as a failed focus with that reason, never assumed.
- **MUST:** a window belonging to an elevated process is reported as a failed focus with that reason (`elevated_target`) when focusing it fails. Whether it is refused even with foreground rights (WF18) is unverified, so the provider does not refuse it up front by its integrity level until the rerun of experiment 10 shows it is.
- **MUST NOT:** use undocumented APIs, such as those for moving between virtual desktops. Behaviour with virtual desktops is whatever the public APIs give, to be recorded by the rerun of experiment 10.

#### Focus and the foreground on Windows

Windows lets a process set the foreground window only if it already holds the foreground, was started by the process that does, or was allowed by it. Experiment 10 confirmed WF17: a windowless background process was refused once the user had moved to another application, and Windows flashed the target's taskbar button instead; the same call succeeded while the process still held the right. The window provider is such a process, so the consumer that is in front when the user acts lends it the right: the panel, which holds the foreground when the user confirms a result, or the command line, which the foreground terminal started.

- **MUST:** on Windows, a consumer lends its foreground right with `AllowSetForegroundWindow` immediately before it sends `focus`, naming the process of the Thing's own provider alone: the process id of that provider's live session in the `providers` result, lent only when the provider has exactly one live session carrying a process id (WD23, revision 28; built by T23 as `process_id`, the schema's `ProcessId`, 0 to 4,294,967,295, in protocol 0.2; the decision is `shared/rust/tfii-foreground-lending`). It never lends to every process (`ASFW_ANY`), nor to process 0. A consumer whose lending fails, because it does not hold the foreground, or that finds no process id for the Thing's provider, still sends `focus`, and the result reports the refusal. The lent right itself stays provisional until the rerun of experiment 10 (section 17). For a browser tab the Thing's provider is the browser bridge's native host, and whether a right lent to the host reaches the browser that must take the foreground is unverified: an open point for the Windows browser bridge (WE8), not decided here.
- **MUST:** the provider restores a minimised window first (`ShowWindow` with `SW_RESTORE`, only if `IsIconic`), then calls `SetForegroundWindow`. `SetForegroundWindow` alone does not restore a minimised window.
- **MUST:** the provider reports focused only if, after a short bounded wait (Appendix A: 300 milliseconds), `GetForegroundWindow` is the target, or a window the target owns, and the target is not minimised. Otherwise it reports failed focus with the existing reason, `foreground_refused`, or `elevated_target` for an elevated process's window; the wait sits inside section 8's focus timeout. It never trusts the return value of `SetForegroundWindow`: experiment 10 saw it return true and make a minimised window the foreground window while it stayed minimised, so the user saw nothing (WF24).
- **MUST:** on both platforms, the time a focus has runs from when its request reaches the provider, not from its turn behind other work. One past its time is answered as timed out and never carried out, since the person has been told that it failed.

## 10. The browser bridge

- **MUST:** one WebExtension serves every supported Chromium browser and Firefox. One native messaging host connects it to the daemon as a provider, so each browser's tabs and windows arrive through the same code.
- **MUST:** the extension reports tabs and windows from the browser's tab and window events, and focuses by activating the tab and focusing its window.
- **MUST NOT:** index private or incognito windows unless the extension's own setting and the configuration file both enable it (revision 47). The window providers still list such a window, under its browser's name alone (section 9).
- **MUST NOT:** read page content. Title, URL and favicon only.
- **MUST:** the native host's manifest allows only this extension's id to launch it. Manifests are files in each browser's folder on macOS and are registered under the user's registry keys on Windows (Plan reading).
- **MUST:** on macOS, a native host signed with a certificate runs only when the program that started it is a browser it is registered with, signed by that browser's own vendor: Edge, Chrome or Firefox, in any release channel, by team and identifier, or one added when the host was built. Those added are compiled into the host, so its signature covers them, and nothing it reads when it runs adds one. Each is a team, an identifier and a family, of 8 at most, held to a strict form both by the build script and as it is compiled. The tool that adds one takes only an app signed with a Developer ID and the hardened runtime that opens web pages and would find the host's manifest, and a build with a certificate asks before it builds in a list other than the installed host's. The browser is matched to the family its arguments give. Its parent must still be the program that started it, which the kernel numbers at every start of a program, so a process that starts the host and then becomes a browser is refused. A browser whose files an update has replaced while it runs is still accepted, on what the kernel holds of its signature. Otherwise the host exits and logs why. A host without a certificate checks its arguments alone, and says so when it starts (revision 51, WD6).
- **MUST:** the native host sends the browser's process id as an anchor (the host's parent process), so the associator can link tabs to the window provider's browser windows when the match is unambiguous.
- **MUST:** URLs are searchable metadata, subject to exclusion rules in the extension's own settings and in configuration (for example, never index tabs whose host matches a banking domain).
- **MUST:** the extension holds its own excluded hosts and private window choice in its own storage, set on its options page, by default no host and private windows left out. A host that either they or the configuration file exclude is excluded, and nothing the file or the native host says loosens what the extension holds. It reports nothing until it has read them, and nothing but a degraded status when they cannot be read or are invalid. A change re-judges every window and tab at once. They are never sent or logged; a problem names a rule by its position (revision 47).
- **MUST:** when three sessions in a row end within 5 seconds of sending their snapshot, as when the daemon refuses what they hold, the bridge reports itself degraded with no Things, and tries a full session again 10 minutes after it first did, whether or not the daemon restarts meanwhile. A session the daemon never welcomed counts for nothing here: the daemon was only away, and the next welcome is answered with every tab.
- **MUST:** the extension asks for the `tabs`, `nativeMessaging` and `storage` permissions and no other, and no host permission.
- **MUST:** the extension's options page offers how much of an included tab is sent: its title and URL (the default), its title and the URL's scheme, host and port alone, or its title alone. The choice is held in the extension's storage only, never in the configuration file, the native host's message or the protocol. It is applied after exclusion is judged on the whole URL, and a change sends the tabs it affects again at once. A title that reads as an address holds back what the URL does. A stored choice that cannot be read is refused with the other settings, never taken for everything (revision 48).
- **MUST:** the options page has the look of the Thyme theme (section 13), whatever the browser's own scheme is: its colours, corners and font, and its glow as the one shadow nearest the theme's, 17 pixels of blur at the theme's strength. The glow goes when the system asks for more contrast or less transparency.
- **MUST:** a URL leaves the browser without its first `?` or `#` and anything after it, and without a user name or password, whatever form it comes in; one that cannot be cut safely is not sent, though its tab is. Exclusion is judged on the whole URL first. This is fixed in the extension and is not a setting (revision 46); the choice of revision 48 can only hold back more. The accepted cost is that a tab cannot be found by text there. The path is still sent, and a title may still hold a search.
- **MUST:** each tab carries its index in its window's tab strip as its `position`, kept current as tabs open, close, move, and are detached and attached, so the tabs whose index shifts are reported changed too, and sent only to a daemon that answered at protocol 0.3 or later (revision 29). A tab left out, private or excluded, leaves a gap rather than renumbering the rest.
- **MUST:** the Firefox extension declares the browsing activity it collects, `data_collection_permissions` with `browsingActivity` required, since tabs' titles and URLs go to another program on the computer, and so needs Firefox 140 or later, the first with Firefox's built-in consent (revision 29).

### The accessibility tab source (not adopted, WD22)

- **Status:** not built. A second source, reading each browser's tab strip through the Accessibility API on macOS and UI Automation on Windows, was evaluated by experiments 16 and 17. WD22 chose the extension bridge alone, on both platforms, on 13 December 2026, on the evidence of experiments 15 and 17, whose results the author keeps privately.
- **Fallback:** it is reconsidered only if experiment 14 shows the extension or its native host refused on the Windows machine. If it is ever adopted, it is a provider through the same contract as every other (section 11), never reads page content, reports nothing from a browser whose private windows it cannot tell apart, and focuses a tab by the accessibility press action, never by synthesised clicks or keystrokes.

**Browsers in use.** On the author's Mac, Firefox. On the author's Windows machine, Edge is the browser in daily use; Chrome and Firefox are used from time to time. Edge is therefore the first browser for every Windows experiment and gate, and Chrome and Firefox follow.

Safari is outside this specification's delivery (WD10, section 20).

## 11. Protocol and transport

- **MUST:** on macOS the transport is a Unix domain socket in a per user directory that only the user can enter, with a socket only the user can read and write. On Windows it is a named pipe (WD15, proposed in revision 27 and decided as proposed by the author in revision 28), with the same property: only the user's own processes can connect. The macOS path was decided in WE5; the Windows pipe name and its values are in `shared/protocol/TRANSPORT.md`.
- **MUST:** on Windows, the pipe's name is per user and per session, so two sessions of the same user never meet. The daemon creates its first instance with `FILE_FLAG_FIRST_PIPE_INSTANCE` and `PIPE_REJECT_REMOTE_CLIENTS`, under a protected security descriptor that names the user as owner and whose only entry grants the user (`O:`, the user's security identifier, `D:P(A;;GA;;;` and the identifier again; the owner is revision 42's). A client checks that the pipe's owner and the user of its server's process are both its own user before it sends anything. Experiment 11 refused an anonymous client and a client whose user was deny only, and a second creator of the held name.
- **MUST:** on Windows, `ERROR_ACCESS_DENIED` when the daemon creates its first instance means the name is already held, by another daemon or by another process of the user; experiment 11 saw that error, not `ERROR_PIPE_BUSY` or `ERROR_ALREADY_EXISTS`. The daemon stops. To report which it was, it connects to the holder, checks the holder's user as any client does, and says hello only to a holder of its own user: another daemon stops it as already listening, and anything else, another user's process included, as `pipe_name_taken`, whose message says the name may be held by another user to keep tfii out.
- **MUST:** on Windows, clients connect at the identification impersonation level (`SECURITY_SQOS_PRESENT` with `SECURITY_IDENTIFICATION`), so a process of the user that adds an instance of the pipe's name, which Windows allows without the first instance flag (experiment 11), cannot act as the client it reaches.
- **MUST:** on Windows, a client, before it sends anything, reads the server's process id (`GetNamedPipeServerProcessId`), opens that process's token, and checks that the token's user is its own. If the user differs, or cannot be read, it closes the connection and fails with `server_user_mismatch`, naming the possibility that another user holds the pipe's name. The pipe namespace is machine wide and the name predictable, so another user can create the name first, with a descriptor of their own; the security descriptor keeps other users out of the daemon's own pipe only, and this check is what keeps a client from sending its titles to someone else's.
- **MUST:** the transport sits behind one interface in `ipc` and `tfii-client`, so everything above it is the same on both platforms.
- **MUST:** on every accepted connection, the daemon checks the peer's user (its user id on macOS, its user's security identifier on Windows, read from the client's process token) against its own and refuses a mismatch (WD6 covers going further).
- **MUST:** on macOS, a daemon signed with a certificate accepts a provider's hello only when macOS says the peer runs the program tfii signs for that provider id, with the daemon's own certificate. The peer is known by its audit token, read when it is accepted, never by its process id alone. The check is made off the daemon's own thread. Whether to check is decided by the daemon's own signature alone: signed ad hoc or not at all, it checks the user only and says so when it starts; one that cannot read its own signature does not start. Consumers are never checked (revision 51, WD6).
- **MUST:** every connection starts with a hello naming the protocol version and the role (consumer or provider). The daemon refuses an unsupported major version, with a reason.
- **MUST:** capabilities are discoverable: kinds offered, filter fields, and the operations each role may call.
- **MUST:** consumer operations are: list, search, get one Thing, focus, list providers with each live session's instance label and status, and, on Windows, the session's process id, read by the daemon from the pipe, so a consumer can lend the foreground to the Thing's own provider alone (WD23, revision 28: the optional field `process_id`, the schema's `ProcessId`, built by T23 in protocol 0.2 and sent only to a consumer that negotiated minor version 2 or later), and subscribe to changes. Provider operations are the lifecycle in section 5.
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
- **MUST:** output closed by its reader, as by a pipe into `head`, ends a command quietly. `focus` still exits with what became of the focus, so one that did not take never exits 0; every other command then exits 0.
- **MUST:** human output strips terminal control characters from provider supplied text, because a tab title containing escape sequences could otherwise rewrite the user's terminal.

## 13. The search panel

The primary interface: a lightweight, keyboard driven search panel. It introduces no workspace management of its own.

- **MUST:** it is a consumer of the protocol and owns nothing else.
- **MUST:** one configured summon trigger summons it above the current desktop context, and it accepts typing at once. The trigger is a double tap of Right Command unless configured otherwise. Configuration may name either:
  - a double tap of any single modifier on one side: left or right Option, Command, Shift or Control; or
  - a key chord: one or more modifiers with one other key, such as Option and Space.
- **MUST:** a double tap is two presses and releases of that modifier within the configured interval, with no other key or modifier pressed at any point between the first press and the second release. A modifier held for longer than the interval, or used in a chord such as Option and a letter, never counts, so typing special characters can never summon the panel.
- **MUST:** a key chord is registered as a system hot key (`RegisterEventHotKey`), which delivers the chord to the panel instead of the frontmost application. It needs no permission at all: experiment 8 registered and received chords with nothing granted and no prompt, and a chord nothing else binds was withheld from the frontmost application (Appendix A). A chord that another application or macOS already binds is delivered to both, and registration still succeeds (experiment 8: Option and Space also opened ChatGPT, Command and Space also opened Spotlight), so a clash cannot be detected at registration. Registration that does fail is shown plainly, naming the chord.
- **MUST:** the double tap is detected by passive event monitors in the panel process that ask for modifier changes only, never for key presses, so the panel is not given what is typed in other applications. They never consume or alter an event, so the key keeps its normal meaning in every other application (WR7).
- **MUST:** whether another key was pressed between two modifier changes is told from macOS's own count of keys pressed (`CGEventSourceCounterForEventType`), which does not say which. A count that has moved since the last modifier change is a key pressed in between. Where the count was read more than 30 milliseconds after the change, the key may have come after it instead, and is taken to have come both before and after: a double tap may then be missed, but Option with a letter, twice, does not summon, unless each letter comes within 30 milliseconds of its modifier and the count is read after it. (30 milliseconds is chosen, not measured, as less than fingers take from a modifier to its letter.) The count leaves out the repeats of a held key, by Apple's header, so a key held since before the first press is not seen.
- **MUST:** from macOS 27.3 the panel needs no permission, checks for none and shows no notice of one (revision 54): on 27.3.1 a test app allowed nothing received every modifier change in other applications, and the count rose with each key.
- **MUST:** before macOS 27.3 the double tap needs Accessibility. The panel watches its trust, never asking for it, and shows a missing grant plainly. On 27.2.1, experiment 7 found that the monitor received every modifier change with Accessibility granted and almost none with nothing granted. The count of keys pressed moves there, seen in CI on 15.8.3 and 26.7.3 (the panel's deviation DP4). A key chord, the tray menu and the link need no permission on any version.
- **MUST:** if a later macOS version requires Input Monitoring for observing modifier keys, WR15 rules out the double tap. Key chords keep working, because they need no monitor. Work on the double tap stops, and the author decides its replacement, asked in the datum's five part form. It is never resolved by requesting Input Monitoring.
- **MUST:** on Windows, the panel offers the same two trigger forms. The default trigger is the key chord Ctrl+Alt+Space, registered with the system hot key API (`RegisterHotKey`), which needs no window, permission or elevation: experiment 12 registered and received it from a windowless process (WD18, revision 27).
- **MUST:** on Windows, Alt+Space (the window menu) and Ctrl+Space (input method switching and editor completion) are never the default trigger, although both register. On layouts with AltGr, Ctrl+Alt is AltGr, so AltGr+Space also fires the default; configuration's clash warning says so.
- **MUST:** on Windows, a chord another program has already registered is refused at registration with `ERROR_HOTKEY_ALREADY_REGISTERED` (1409), unlike macOS, and so are chords the system holds, such as Win+Space, Win+L and Ctrl+Alt+Delete (experiment 12). The panel reports the refusal plainly, naming the chord, and does not fall back to another chord. A chord that registers is taken from every application, including one that uses it inside itself, so configuration's clash warning names that loss for chords common applications use, such as Ctrl+Shift+Space.
- **MUST:** on Windows, the double tap is an opt in, detected by a low level keyboard hook (`WH_KEYBOARD_LL`), which experiment 12 installed with no permission or elevation. Right Shift is the only modifier offered for it. The Left Control press that Windows itself sends with each AltGr press (an injected event, or scan code 0x21D) is ignored, so it never resets the detector between two taps. Right Shift is offered with the clash warning for double Shift (WF20), and the default interval of 350 milliseconds; every intended double tap in experiment 12 fell well inside that. Whether the panel can bring itself to the front after a hook double tap, and after a hot key, is unverified (section 17's reruns); if it cannot after a double tap, the opt in is withdrawn and the author decides its replacement. Control and the Windows keys are not offered: Control double taps are unverified, since experiment 12 recorded none, and the Windows key opens the Start menu on release. The hook does not see the sign in screen, and may not see keys sent to an elevated application (WF18); the panel documents both, as it documents Secure Keyboard Entry on macOS.
- **MUST:** while the panel is open, a single press of Escape dismisses it, and so does the summon trigger.
- **MUST:** the double tap detector is a pure state machine, separate from the event monitor, so its timing rules are tested without a keyboard.
- **MUST:** configuration warns, naming the clash, when the summon trigger is one that macOS or a common application is known to bind (WF5), and accepts it, because the user may have turned that binding off. The warning is shown once, when the trigger is first set or changed, and not again on later starts; the panel remembers which trigger it last warned about. The list of known clashes is one table, recorded in Plan; it names Claude desktop's double Option, JetBrains IDEs' double Shift and double Control, macOS's optional double Command for Siri, and chords known to be bound, such as Command and Space for Spotlight and Option and Space for ChatGPT and Claude desktop. An unparseable trigger, a chord with no modifier, and a chord whose only modifier is Shift on a character key (a letter, digit, punctuation or Space, which as a system hot key would take that character from every application) are refused. The trigger's configuration text is at most 64 UTF-8 bytes, checked before parsing (both accepted by the author on 12 December 2026).
- **MUST:** the default double tap interval is 350 milliseconds, configurable from 100 to 1000 milliseconds inclusive (accepted by the author on 12 December 2026); a value outside the range is refused, never clamped. The interval bounds the time from the first press to the second, and how long each press is held; the summon fires on the second release. Experiment 7 measured the author's double taps at 110 to 280 milliseconds from first press to second.
- **MUST:** the panel documents the remaining limitation (WF6, WF16): Secure Keyboard Entry does not stop the summon, because modifier changes still reach the monitor, but in experiment 7 it appeared to withhold other key presses. Whether macOS counts keys pressed while it is on has not been tried, so a letter typed between the two taps may then go unseen.
- **MUST:** results update as the user types. Keyboard navigation and confirmation focus the selected Thing; the panel dismisses itself after a successful focus, and dismisses without acting when it loses focus.
- **MUST:** Return acts on the query as it stands. Pressed before its results have arrived, it waits for them and then focuses the one selected; typing more withdraws it. A row the person moved to or clicked is focused at once, since they saw it.
- **MUST:** a focus belongs to the summon it was asked in. While it is in flight a second Return does nothing, what is typed is searched, and the panel losing focus does not dismiss it. Escape or the trigger hides the panel but does not call the focus back. If that focus then fails, the panel is shown again with the reason and its results. If the panel was summoned again meanwhile, a success leaves the new summon alone, a failure is shown in it beside its own results, and if that too was dismissed nothing more is shown. A focus failure stays shown, also when the results behind it cannot be brought back, until a search begun after that is answered.
- **MUST:** Thing kinds and applications are told apart by icon and text label, never by colour alone (datum 0.16).
- **MUST:** the panel's look comes from a theme: a set of named design tokens (colours, font, outline, glow, corner radius) in one format defined once under `shared/`, which both panels read, so no colour or size is written in either panel's code.
- **MUST:** the native panel uses at most 3% of one core at full clock while an arrow key is held at 30 a second, while typing at 10 a second and while Things change at 10 a second, and next to nothing while open and left alone or hidden. No visible frame is dropped or delayed to meet it.
- **MUST:** a row of the result list is as tall as its own lines: the theme's `row_pitch` for a title and a detail line, and one detail line more for a Thing with neighbours to show. Rows stand directly under one another with their lines and icon centred, so the gap between the lines of any two rows is the same. The list has room for `visible_rows` rows of three lines; from the top it shows only rows that fit whole, and the selected row is always whole, however the list was scrolled to it. Once scrolled, the native list may show part of the row at the edge away from the selected one, as the platform's lists do; the drawn panel never does. The neighbours' line has the detail line's font and colours. Otherwise the native and the drawn panel follow the same rule (revision 33; `shared/theme/README.md`, Layout).
- **MUST:** the default theme is Thyme, the look every punkdev tool shares: a near black violet panel (`#12131c`), neon violet text (`#f894f8`), dimmer violet for secondary and context text (`#e48be6`, `#d583d7`), a one unit violet outline (`#f59ef3`) with a soft glow of the same hue, rounded corners, and JetBrains Mono. The selected row inverts: panel coloured text on the violet. Its file is that of release 1.1.0 of the Thyme theme's own repository, `https://github.com/punkdev-fyi/thyme-theme`, kept unchanged and checked against the release's SHA-256, `b4044e0fa40fe2f25b95ebe333184c0ca1eed330245d2274e7a6b066668918ad`, at every commit. Another release is taken only by changing the version and digest here. The theme is never fetched while tfii runs.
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
  - on macOS, while the window provider reports `permission_missing`, "Choose what tfii can see…", which opens the permission window;
  - Search, which summons the panel, showing the configured trigger;
  - Panel style, native or drawn (WD21);
  - Theme, listing the built in and user themes;
  - Start at login;
  - Quit, which quits the panel app only, never the daemon.
- **MUST:** the icon and menu are reachable by keyboard and screen reader: on macOS through VoiceOver and the menu bar's keyboard navigation, on Windows through Win+B and arrow keys, as Thyme documents. The icon's accessible description is "The fuck is it?" with the status. On macOS it is also the icon's tooltip, which appears only over the icon, and is never shown again or moved by the icon being brought up to date.
- **MUST:** configuration may hide the icon (`show_in_tray`, true by default), because the trigger is the main way in. Hiding it never hides a failure: one the panel would show is still shown when summoned.

### The permission window

On macOS the panel explains the one permission tfii needs in a small window (revision 55).

- **MUST:** it says what the permission is for, where to click, what tfii does with it, and that the permission is wide. From macOS 27.3 it also says that macOS shows several red warnings, the same for any application that asks, and what Choose Apps does. Before macOS 27.3 it names Accessibility and says nothing of those.
- **MUST:** it opens by itself once only, the first time the window provider reports `permission_missing`, for every application or for some, and never over the question about Start at login. That it has opened is remembered as it opens. After that it opens only from the menu.
- **MUST:** it closes when the provider reports itself healthy.
- **MUST:** its button opens exactly `x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility`, a constant in the panel, and only when the person presses it. No other address, no part of one from a provider, a Thing, a setting or a link, and no other event may open anything. It is the one exception to WR1, and changes no setting. An address that does not open is reported.

### The drawn panel (experiment, WD21)

Beside the native panel, each panel app offers a drawn panel: the same panel drawn by tfii itself into a pixel buffer, as the author's Thyme clock draws itself, so it looks the same on both platforms. It exists so the author can compare the two styles in daily use; one is retired afterwards (WD21).

- **MUST:** the panel style is chosen in configuration, `native` or `drawn`. Native is the default. A change takes effect at the next summon, without a restart.
- **MUST:** the drawn panel follows every rule in this section except where a rule below says otherwise. It reads the same theme files and tokens, takes the same trigger, talks to the daemon through the same view model and client, and dismisses and focuses the same way. Only the drawing and the presenting differ.
- **MUST:** drawing is done by `shared/rust/tfii-drawn-panel`, a pure crate with no platform code that lays out a frame from the view model's state and the theme and returns a premultiplied BGRA buffer. It declares `#![forbid(unsafe_code)]`. Each panel app links it through `tfii-drawn-panel-ffi`, a C ABI crate on the unsafe list, and adds only a presenter: on macOS a non activating borderless panel whose layer shows the buffer as its contents; on Windows a layered window updated with `UpdateLayeredWindow`.
- **MUST:** text in any script is drawn correctly: shaped, laid out in both directions, and drawn from the theme's font with the system's fallback fonts for characters it lacks, found through CoreText on macOS and DirectWrite on Windows. Each character goes to the first of these fonts that can draw it, which having the character does not prove. No title is drawn as empty boxes, and none is blank: a character no font can draw is an empty box, counted in the frame's report. Spike S2 drew CJK, emoji and Arabic titles as boxes without these.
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
  - private window indexing, which the browser extension's own setting must allow as well (section 10)
  - exclusion rules (by application, kind, or URL host)

  One thing is kept elsewhere: the browser extension's own excluded hosts, private window choice and choice of how much to share, in its browser's storage (section 10, revisions 47 and 48). They are the one exception to one configuration file, because the file is open to every program of the user, and it can only add to what they leave out.

  Unknown keys are rejected, and an invalid file leaves the last good configuration running, with the reason logged and shown. With none to run, the browser bridge reports no window or tab until the file is mended (revision 43).
  The file is `configuration.json`, JSON, with the format version 1 defined by `shared/configuration/tfii-configuration.schema.json` and described in `shared/configuration/README.md`; a missing file means every default. A reason for a refusal names the field and a rule's position, never a value from the file. The last file accepted is kept as `configuration.last-good.json` beside it, and applied by a reader that starts with an invalid file (T28). Version 1 holds the browser bridge's two keys so far; the others in the list above are added as optional keys of the same version.
- **MUST:** the daemon starts at login, through a LaunchAgent on macOS and through a per user scheduled task with a logon trigger on Windows (WD19, proposed in revision 27 and decided as proposed by the author in revision 28). The task starts the daemon only.
- **MUST:** on Windows, the daemon's own recovery is a repetition trigger on the same task (Appendix A: every 5 minutes), with `MultipleInstances` set to `IgnoreNew`, so a running daemon is left alone and one that has ended is started again within the interval, and with no execution time limit (`PT0S`), so the task never ends a daemon that has run for long. Task Scheduler's restart on failure is not used: experiment 13 found it restarted neither a program that was killed nor one that exited with a non zero code. Both settings, and the repetition's behaviour, are still to be confirmed by the rerun of experiment 13 (E3).
- **MUST:** which providers tfii owns comes from one table built into the daemon, giving each owned provider id and whether it runs as a single instance. It never comes from a provider's hello, because that would mean trusting the provider to describe itself. The daemon refuses a second concurrent session for a single instance owned provider id, so nothing can run alongside the real window provider claiming to be it.
- **MUST:** providers whose lifecycle tfii owns (in this delivery, the window provider) each run under their own LaunchAgent on macOS, which keeps them running and restarts them with launchd's throttling (WD2); on macOS the daemon never launches a provider. On Windows (WD19, revision 28), the daemon starts the window provider and supervises it, starting it again after it ends with a bounded backoff (Appendix A: from 1 second, doubling to at most 60 seconds). WD2's reason for keeping the daemon out of launching, that macOS attributes a permission grant to the launching process, has no counterpart on Windows, where the provider holds no permission. A new session from an owned provider after an unexpected end is counted as a restart and reported through the daemon.
- **MUST:** on Windows, nothing tfii installs or runs needs administrator rights; it installs per user.
- **MUST:** on macOS, the panel is installed in an Applications folder, `/Applications` or the user's own. macOS cannot resolve an application outside one, so System Settings cannot list it for the Accessibility grant (WF15), which the double tap needs before macOS 27.3 (section 13).
- **MUST:** providers whose lifecycle belongs to another application are never started, kept running or restarted by tfii. In this delivery that is the browser bridge's native host, which the browser starts and stops. When such a provider's session ends, its Things are removed (WR9), the end is reported, and nothing is counted as a failure or retried.
- **MUST:** the panel reads its settings when it starts. Choosing one in its menu stores that one alone, so a setting edited by hand since is kept, and is used from the next start.
- **MUST:** the configuration holds no Thing data.

### Installing

- **MUST:** tfii can be installed from its source, by a script that builds and places it, and on macOS with Homebrew, by people without the tools to build it (WD24).
- **MUST:** installing with Homebrew takes two commands: Homebrew's own, and `tfii-setup`, which places tfii for the user as the source installer does and then opens the panel. `tfii-remove` takes it away again. Homebrew may not write in the home folder, so its own command cannot do either.
- **MUST:** both ways run the same installer, which checks every program's signature and identifier before it changes anything, so a refused install leaves a running one running. Either can follow the other, and with the same certificate the permission is kept.
- **MUST:** the Homebrew package is made only from a tagged release signed with tfii's own certificate (WD12), holds the licence of everything linked into it, and holds nothing that names its builder's folders or any browser its builder added (section 10).
- **MUST NOT:** ask for administrator rights, change a privacy setting, or hide that Apple has not checked the package.

## 16. Decisions

Asked in the datum's five part form during Plan. Recommendations are labelled as such.

| ID | Decision | Options | Recommendation or resolution | Blocks |
|---|---|---|---|---|
| WD1 | Names | | **Resolved:** The fuck is it?, short name and executable `tfii`, daemon `tfiid`, configuration folder `tfii`. Plan confirms nothing on a stock macOS install already answers to `tfii` or `tfiid` | |
| WD2 | How built in providers run | (a) their own executables, launched by the daemon; (b) their own executables, each launched by its own LaunchAgent; (c) the daemon's binary run as separate processes; (d) threads inside the daemon | **Resolved:** (b). The rule was to choose whichever launch keeps the grant on the provider alone. In experiment 3, a provider launched by the daemon had its Accessibility request attributed to the daemon as the responsible process, which is the outcome (a) risked; as its own launchd job, the provider held the grant alone. (c) and (d) share the daemon's identifier, so they contradict section 22. Applies only to providers whose lifecycle tfii owns (section 15), and to macOS: on Windows, where no permission grant is attributed to a launcher, WD19 has the daemon start and supervise the window provider (decided in revision 28) | |
| WD3 | Panel technology | A Swift AppKit app consuming generated Swift types; Rust with Objective-C bindings | **Resolved (reaffirmed in revision 16):** Swift. The panel is a pure consumer, so the language boundary costs nothing, and AppKit panels, global event monitors and VoiceOver are first class there. The core stays Rust. Spike S1 tried one Rust panel for both platforms and kept native | WE9 |
| WD4 | Wire format | JSON-RPC 2.0 as newline delimited JSON; length prefixed JSON; a binary format | JSON-RPC 2.0 over newline delimited JSON: every language can speak it, and it is readable when debugging. Bounds are enforced per line | WE2 |
| WD5 | Schema direction and code generators | The schema as source, generating Rust, Swift and TypeScript; Rust types as source, generating the schema | **Resolved:** the schema as source, since the protocol must outlive any one language. Rust from `typify`; TypeScript from `json-schema-to-typescript`, with run time bounds from `ajv` compiled from the same schema; Swift from `shared/rust/tfii-swift-codegen`, because no existing Swift generator keeps the schema's strictness (WF9). Recorded under datum 0.13 in the shared Plan record | WE2 |
| WD6 | Authorisation beyond same user | Same user only; also an allowlist of provider ids in configuration; also code signature checks on peers | Same user, plus provider registration only for provider ids enabled in configuration. An enabled provider id accepts every session up to the concurrent session bound, so browser instances need no listing in advance. Code signature checks alone would not stop another program of the user reading the registry, since it can run the command line; so consumers stay same user only, and on macOS a provider must be the program tfii signs for its id, where tfii is signed with a certificate (revision 51). Windows is open (T80) | WE5 |
| WD7 | Showing associated Things | Collapse the generic one into the richer one; show both, grouped | Collapse: a browser window from the window provider is shown as the context of its tabs, not as a second result | WE3, WE4 |
| WD8 | Fuzzy matcher | `frizbee`; `nucleo-matcher` | **Resolved:** `frizbee`: MIT, maintained, and fastest in experiment 6. `nucleo-matcher` ranks short queries slightly better but is MPL-2.0 and unreleased since 2024. Tie breaks belong to `search`'s ranking, not the matcher | |
| WD9 | How the panel is summoned | | **Resolved:** a configured trigger, by default a double tap of Right Command, detected by a passive global event monitor of modifier changes, which needs no permission from macOS 27.3 and Accessibility before it (section 13, revision 54); or a configured key chord, registered as a system hot key. If a later macOS version changes the monitor's permission, section 13's stop applies to the double tap. An event tap is ruled out because it needs Input Monitoring (WR15); a registered hot key alone cannot detect a double tap, so it serves chords only; Escape is ruled out because the frontmost application acts on it | WE9 |
| WD10 | Safari | A Safari web extension in a containing app; a scripting based provider | Outside this delivery. Both routes need packaging or permissions out of proportion to it; revisit under section 20 | |
| WD11 | Minimum macOS and Windows versions | Read in Plan | The oldest version whose Accessibility and extension behaviour Plan verifies. The macOS minimum is 15 (revision 56), the oldest version the panel compiles for unchanged and Homebrew supports. CI runs the tests and starts the release on 15 and 26. Experiments 1 to 4 and 7 have been run on macOS 27.2.1 only, so before it tfii is marked unverified: whether windows are found and raised, and the double tap works, has not been tried by hand. Author decision to leave it so. The double tap needs no grant from 27.3 (revision 54), and the count of keys it reads is verified on 27.3.1 only. The Windows minimum is the oldest version experiments 9 to 14 cover | WE7, WE11 |
| WD12 | Signing | | **Resolved:** reuse the signing identity The Front Buttons already uses. A signing certificate belongs to the developer, not to one app, so it can sign every tfii executable. Each tfii executable gets its own identifier, distinct from The Front Buttons' and from each other's, because macOS keys permission grants to the designated requirement, which for this certificate is the identifier and the signing certificate's leaf hash, with no team (WF7). The identity is the self signed certificate `The Front Buttons Signing`. Anyone building tfii may use one made on their own Mac by `packaging/macos/setup-signing.sh`, `tfii Signing`, which a build prefers when it is there and no identity is named (revision 49); the identifiers are the same. Published releases are signed with a certificate of tfii's own, also called `tfii Signing`, and not The Front Buttons': packaging holds its SHA-256 and refuses any other, because another would cost everybody their grant (since v0.3.1, written down in revision 57). Experiment 4 confirmed a grant survives a rebuild that changes the code. Identifiers: `io.github.thescottbot.tfiid`, `io.github.thescottbot.tfii-provider-macos-windows`, `io.github.thescottbot.tfii-panel`, `io.github.thescottbot.tfii-browser-native-host`, and for the command line `io.github.thescottbot.tfii` (author, 16 December 2026, keeping the `io.github.thescottbot` prefix) | WE10 |
| WD13 | Licence | | **Resolved:** MIT | |
| WD14 | Extension distribution | Chrome store, Firefox signed unlisted, or developer installs | Developer install for Chromium browsers first; a self distributed signed build for Firefox, because regular Firefox only keeps signed extensions installed | WE8 |
| WD15 | Windows transport | A named pipe whose security descriptor admits only the user; a Unix domain socket, which Windows also supports | **Resolved (revision 28):** as proposed in revision 27, a named pipe, per user and per session, named `\\.\pipe\tfii-<user SID>-<session id>`, under a protected security descriptor naming only the user, refusing remote clients, its first instance created with `FILE_FLAG_FIRST_PIPE_INSTANCE`, and the client's user read from its process token on connect. `ERROR_ACCESS_DENIED` at creation means the name is already held; clients connect at the identification level and refuse a server whose process token is not their own user with `server_user_mismatch`; a name held by anything but a daemon of the user stops the daemon with `pipe_name_taken`, and `user_unknown` and `daemon_already_listening` take their Windows meanings (section 11, `shared/protocol/TRANSPORT.md`). Author decision on 15 December 2026, as proposed. Proposed on 15 December 2026, as WD15 first proposed, on the evidence of experiment 11, whose results the author keeps privately: the user connected and was read both from its process token and by impersonation, and an anonymous client, a deny only client and a second creator of the name were refused; no remote client and no second real user were tried. A low integrity and an elevated client of the same user are left to WE5's Windows tests | WE5 Windows transport |
| WD16 | Windows window enumeration | Win32 window enumeration with event hooks; UI Automation | **Resolved (revision 28):** as proposed in revision 27, Win32 enumeration and WinEvent hooks, and no UI Automation, with section 9's publishing rule; its provisional cases stay provisional until the rerun of experiment 9 (E3). Author decision on 15 December 2026, as proposed. Proposed on 15 December 2026 on the evidence of experiment 9, whose results the author keeps privately: Win32 alone gave every title tried, an elevated application's included, the author judged the rule's kept list right, with a reservation, and the hooks matched every change of title, visibility, minimised state, cloaking and foreground. Another virtual desktop and a visible Store application were not exercised, and wait on the rerun (section 17); a JetBrains IDE was not opened either, and no rerun yet includes it | WE11 |
| WD17 | Windows panel technology | C# and WinUI 3 consuming generated C# types; Rust with the `windows` crate and native controls | **Resolved (revision 16):** C# and WinUI 3, by analogy with WD3: native components and first class Narrator support, with the protocol types generated by a C# generator beside `tfii-swift-codegen`. Author decision after spike S1; the Windows Plan reading and experiments may still raise findings against it | WE12 |
| WD18 | Windows default summon trigger | A double tap of a modifier that exists on Windows keyboards; a chord | **Resolved (revisions 26 and 27):** the key chord Ctrl+Alt+Space, registered with the system hot key API; never Alt+Space or Ctrl+Space as a default. A chord already registered by another program is refused at registration (`ERROR_HOTKEY_ALREADY_REGISTERED`, 1409) and reported, and a chord that registers is taken from every application (section 13). The double tap, through a low level keyboard hook, is an opt in for Right Shift only; Control and Windows key double taps are not offered, being unverified. Right Command does not exist on Windows keyboards, Right Alt is AltGr on many layouts, and JetBrains binds double Control and double Shift on Windows too (WF19, WF20). A chord by default was decided on 13 December 2026, on the evidence of experiments 15 and 17; the chord and the opt in key by the author on 15 December 2026, on the evidence of experiment 12; the results of all three are kept privately by the author | WE12 |
| WD22 | Browser tab source | The extension bridge; the accessibility tab source; both, with the accessibility source used where the extension is absent or refused | **Resolved (revision 26):** the extension bridge only, on both platforms. The accessibility tab source is not built (section 10); it is a recorded fallback, reconsidered only if experiment 14 shows the extension or its native host refused on the Windows machine. Author decision on 13 December 2026, on the evidence of experiments 15 and 17, whose results the author keeps privately | WE8 |
| WD21 | Panel style | Keep the native panel; keep the drawn panel; keep both | **Open until the retirement review:** both are built, native the default and drawn an opt in experiment (revision 18). The review is held when the author has used both styles daily on both platforms; the author chooses, and the other style, its code and its tests are removed. If the drawn panel is kept, its accessibility reaches full parity with the native panel's and section 13's native rule is rewritten before the native panel is removed | WE14, WE15 |
| WD20 | Windows code signing | Sign every Windows executable with a certificate the work machine trusts; leave them unsigned | **Resolved for now (revision 26, kept in revision 28):** the Windows executables ship unsigned. Revisited after experiments 9 to 13 and kept on 15 December 2026, as nothing in them was blocked; tfii never asks for a policy exception on the author's behalf. Author decision on 13 December 2026, on the evidence of experiments 15 and 17, whose results the author keeps privately, confirmed on 15 December 2026 | WE13 |
| WD19 | Windows login start and supervision | A per user scheduled task with a logon trigger and restart on failure; the user's Run registry key; the daemon supervising | **Resolved (revision 28):** as proposed in revision 27, a per user scheduled task with a logon trigger starts the daemon only, needing no administrator rights; the daemon starts and supervises the Windows window provider with bounded backoff; the daemon's own recovery is a repetition trigger on the same task, with `MultipleInstances` `IgnoreNew` and no execution time limit (`PT0S`), the repetition's behaviour still to be confirmed by the rerun of experiment 13 (E3) (section 15; the interval and backoff are in Appendix A). Author decision on 15 December 2026, as proposed. Proposed in place of one task per executable with restart on failure on 15 December 2026, on the evidence of experiment 13, whose results the author keeps privately: Task Scheduler restarted neither a killed program nor one that exited with a non zero code, so the task cannot supervise tfii. That task was started on request, so the logon trigger itself was not exercised; WE13's author gate after a restart covers it | WE13 |
| WD23 | How a consumer lends the foreground to the Windows window provider (section 9) | (a) a new optional field, the provider's process id, in each session of the `providers` operation's result, and the consumer calls `AllowSetForegroundWindow` for that process just before sending `focus`; (b) the consumer calls `AllowSetForegroundWindow(ASFW_ANY)` just before sending `focus`; (c) the consumer lends the right to the daemon, whose process id it can read from the pipe (`GetNamedPipeServerProcessId`), and the daemon lends it on to the provider | **Resolved (revision 28):** (a), an author approved additive change to the contracts frozen in revision 23: an optional process id for each session in the `providers` result, which the daemon reads from the pipe, with a new minor protocol version, built by T23 (schema, generated Rust and Swift, daemon, command line and panel). Section 9's lending rule names the window provider's process. Author decision on 15 December 2026, as recommended. The recommendation's reasoning: the provider's process id is not knowable to a consumer under the frozen contracts (revision 23): no field carries it, and a Thing's process id anchor names the window's application, not the provider. (a) lends the right to one named process, the one the daemon accepted as the single instance window provider, for the moment until the next input; it needs a schema change, a new minor protocol version, and the daemon to read the provider's process id from the pipe. (b) needs no change, but opens the foreground to every process of the user until the next input, so any of them could take the foreground and the keyboard from the user in that window, which is exactly what the foreground lock exists to stop. (c) needs no schema change and lends the right to named processes only, but rests on the daemon being allowed to pass a lent right on, which no experiment has tried, and adds a hop inside the focus timeout | WE5 schema, WE11 focus, WE12 |
| WD24 | How people without the build tools install tfii on macOS | A Homebrew formula; a Homebrew cask; an app notarised by Apple; source only | **Resolved (30 December 2026, written down in revision 57):** a formula, in a tap of the author's own. macOS quarantines what a cask downloads, and a quarantined app that Apple has not checked does not open. Notarising needs a paid Apple membership, which the author has put off. No Windows release is public yet | WE10 |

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
7. Before granting anything, start the panel's monitor and record every permission prompt macOS shows, and which System Settings list the panel appears in. Then grant the panel Accessibility only, and double tap each candidate modifier over a dozen common applications, including a JetBrains IDE and a terminal with Secure Keyboard Entry on and off. Record detection, any application or macOS feature that acts on the double tap (for the clash table), whether Secure Keyboard Entry hides modifier changes, and a comfortable default interval. On 30 December 2026 the part with nothing granted was repeated on macOS 27.3.1 with a test app, which also read the count of keys pressed (section 13, Appendix A); it has not been repeated on 27.2.
8. With no permission granted, register a key chord as a system hot key in the panel, and press it over a dozen common applications. Record whether it is delivered, whether the frontmost application also receives it, any permission prompt, and what registration reports for a chord another application already holds.

**Experiments, on the author's Windows machine, which is a managed work machine (WF21):**

9. Run on 15 December 2026; its results are held privately by the author. Enumerate top level windows of a dozen common applications, including a JetBrains IDE, a browser, a terminal, a Store application and an elevated application. Record titles obtained, what the publishing rule must filter, windows on other virtual desktops, minimised windows, and event hook reliability (WD16).
10. Run on 15 December 2026; its results are held privately by the author. Focus a window from a background process with no window of its own: a minimised window, a window on another virtual desktop, and an elevated application's window. Record what the public APIs do, and which focuses are refused (WF17, WF18).
11. Run on 15 December 2026; its results are held privately by the author. Create a named pipe restricted to the user, connect as the user, and confirm another user's process is refused; read the client's user from its process token (WD15).
12. Run on 15 December 2026; its results are held privately by the author. Install a low level keyboard hook with no elevation, and double tap each candidate modifier over a dozen common applications, an elevated application and the sign in prompt. Register a chord with the system hot key API, including one another application already holds, and record what registration reports. Record detection, anything that acts on each double tap (the Windows clash table), and a comfortable interval (WD18, WF19, WF20).
13. Run on 15 December 2026; its results are held privately by the author. Create a per user scheduled task with a logon trigger and restart on failure, without administrator rights; kill its process and record the restart (WD19).
14. Load the extension in Edge first, then Chrome and Firefox, on Windows with the native host registered under the user's registry keys, and record tab events, focus behaviour, and whether focusing a tab brings the browser to the front.
15. Run on 13 December 2026; its results are held privately by the author. Run first, before the others: record the work machine's policies that bear on tfii, by reading them rather than by trying to get round them. Whether an unsigned executable runs from the user's own folders (application control, SmartScreen); whether the browsers allow an extension that is not from their stores, and a native messaging host registered per user (the browsers' extension and native messaging policies); whether a per user scheduled task and a low level keyboard hook are allowed; and what endpoint security reports for each. Nothing in this experiment changes a policy or asks for an exception (WF21, WD20).
16. On the Mac, with Firefox and only the Accessibility permission tfii already holds, read the tab strip of every window: on the current Space, another Space, full screen and minimised. Record which tabs and titles are exposed, whether the active tab's URL is, whether a private window can be told apart, which change notifications arrive for a tab added, retitled, moved and closed, and whether pressing a tab element selects it and the window can then be raised. Measure Firefox's CPU and memory with and without the tree being read, at 10 and 100 tabs (WD22).
17. Run on 13 December 2026; its results are held privately by the author. On the Windows machine, after experiment 15, repeat experiment 16 through UI Automation with no elevation: Edge first, then Chrome and Firefox. Also record whether reading the tree turns on the Chromium browsers' full accessibility mode, its cost at 10 and 100 tabs, which UI Automation events arrive, and whether the machine's endpoint security reports anything (WD22, WF21).

**Reruns of experiments 9 to 13 (E3).** The evaluation of the 15 December 2026 runs left these cases unexercised or unsettled. The experiment kit is extended to run them, in one short session on the Windows machine:

- Experiment 9: a window on another virtual desktop; a visible Store application; and the event watch with events counted for publishable windows only, so a short lived invisible window no longer counts as a missed event.
- Experiment 10: the `AllowSetForegroundWindow` path itself, a foreground process lending the right before the probe focuses an ordinary, a minimised and an elevated window; an elevated target with foreground rights, to settle WF18; a minimised window restored, with the author typing a letter afterwards and saying where it went; and a window on another virtual desktop.
- Experiment 12: a round with an elevated application in front, double tapping Right Shift, a modifier known to record, so a miss there means User Interface Privilege Isolation; a round at a comfortable pace; for each chord, whether the front application also acted on it, answered yes or no; and whether the panel can bring itself to the front after a hot key and after a hook double tap.
- Experiment 13: the repetition trigger with `MultipleInstances` `IgnoreNew` and no execution time limit (`PT0S`) starting a killed program again within the interval, and leaving a running one alone.

The kit's redaction is also to exempt well known system window class names, such as the Store core window's, which the 15 December 2026 run replaced with a placeholder, losing what the evaluation needed. That is a kit change for E3, not a rule of this specification.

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
  - on every push to `main` and every pull request, CI jobs on a pinned nightly toolchain running Miri over the codec and grammar tests and a short run of every fuzz target (datum 0.10 and Stage three; once a night until revision 57); every other job builds on stable. No run on `main` is cancelled or dropped for a later one
  - trunk based git hooks (pre-commit, commit-msg, pre-push) and a commit message check of the Conventional Commits rules with a required scope and body and no attribution line; every check is listed once in `.githooks/checks.sh`, which the hooks and CI both run, and commit messages are checked after a recorded history baseline
  - tests of the hooks themselves, in throwaway repositories, each rule seen to refuse a planted violation (revision 57)
  - a check that the repository, `shared/` and every product directory carry the documents the datum's Part 2 always requires (revision 57)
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
  - a ranking table of queries against a fixture registry, including the StopBath table in section 7, where all six rows (five before revision 29) appear in the first ten results, and every Thing whose own title matches ranks above every Thing that matches only through a parent's title
  - grammar acceptance and rejection, plus a fuzz harness on the grammar
  - context lines for nested Things
  - recency changing order only when enabled
  - matching ignores Unicode Cf characters: a title carrying a zero width space, a joiner, a direction mark or a byte order mark inside a word matches the word typed without it, a query carrying one matches the title without it, and the Thing's title is returned unchanged (revision 27)
  - a latency benchmark against the Appendix A target
- **Done when:** green, with the benchmark recorded.

### WE5: IPC server, client library and supervision

- **Work:** the socket with directory and file permissions; peer user checks; role handling; consumer operations; provider sessions; subscriptions without replay; focus routing with timeouts; recognising a new session after an unexpected end as a restart; the `tfii-client` library; the provider contract suite and both doubles (WD2, WD6).
- **Excluded:** concrete providers and consumers; launching or supervising any provider on macOS (WD2). On Windows the daemon's supervisor of the window provider, decided by WD19 (revision 28), is built in WE13.
- **Assumptions to verify:** the socket path. On Windows, WD15 as decided in revision 28 and the pipe name in `shared/protocol/TRANSPORT.md`; the Windows transport is built after the rest of WE5, by its own item (T24, built 15 December 2026; its Windows tests await their first run on Windows continuous integration, and the bounds it proposes are in `shared/protocol/TRANSPORT.md`, section 1, awaiting the author).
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
  - a new session from the same owned provider after an unexpected end is counted as a restart, and on macOS the daemon starts nothing itself
  - a provider whose lifecycle belongs to another application is never restarted, and its session ending is not counted as a failure
  - the provider double passes the contract suite
  - on Windows: the daemon's first instance carries the protected descriptor naming only the user, read back, and refuses remote clients
  - on Windows: clients under an anonymous token, a deny only token, and a low integrity or AppContainer token of the user are refused; an elevated client of the user connects
  - on Windows: a peer whose process token cannot be read is refused as unknown, and another user's (simulated at the peer check boundary) as a mismatch
  - on Windows: a second daemon meets access denied and stops as already listening; a name held by a process that is not a daemon, or by another user's process (simulated), stops it with `pipe_name_taken`
  - on Windows: a client opens at the identification level, and refuses a server whose process token user is not its own, or cannot be read, with `server_user_mismatch` before it has written a byte
  - on Windows: `providers.list` gives each provider session the process id the daemon read from the pipe (WD23, built by T23 as `process_id` in protocol 0.2)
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
  - on Windows, `focus` lends the foreground to the process of the Thing's own provider, named by the `providers` result (WD23), before sending, and still sends `focus` when lending fails, reporting the refusal with the focus failed exit code
  - `summon` opens exactly `tfii://summon` through the platform's link opener (behind a test double), and exits with the panel unavailable code when nothing answers it
- **Done when:** green.

### WE7: macOS window provider

- **Work:** section 9 in full: enumeration, observers, resync, focus, degraded status and anchors.
- **Excluded:** private APIs; anything needing a WR15 permission.
- **Assumptions to verify:** WD11.
- **Tests first:**
  - the provider passes the contract suite against the daemon double, with the Accessibility layer behind a test double
  - degraded status appears when the permission check reports no grant
  - with some applications refused, the others work, each refused one is listed by its name, and the status gives their number (revision 53)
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
  - double tap watch tests: only modifier changes are asked for; the count of keys starting again at 0, read late, or moved by typing before and after the taps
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
  - tray menu: each item does what it says against a client double; the daemon unreachable mutes the icon and states why in the status line and the accessible description; the icon brought up to date with the same status leaves its tooltip alone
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
- **Excluded:** distribution beyond the author's machines and WD14, until WD24, which adds the Homebrew package (section 15).
- **Assumptions to verify:** none left from Plan.
- **Tests first:**
  - the installer and uninstaller seen to fail on a planted bad path
  - the installer refuses to place the panel outside an Applications folder
  - a test that the daemon opens no network listener
  - a test that nothing under the user's folders gains Thing data after a session
- **Done when:** green, plus an author gate: after a reboot the double tap summons the panel without opening a terminal, and the success criteria in section 19 hold on the author's Mac.

### WE11: Windows window provider

- **Work:** section 9's Windows part in full: enumeration, event hooks, resync, publishing rule, Store application frames, focus with the foreground lent by the consumer, the success check, failure reasons and anchors (WD16, WD23).
- **Excluded:** undocumented APIs; anything needing elevation; UI Automation.
- **Assumptions to verify:** the reruns of experiments 9 and 10 (section 17); WD11; WD16's provisional cases; the lent right of WD23, which the rerun of experiment 10 exercises.
- **Tests first:**
  - the provider passes the contract suite against the daemon double, with the Win32 layer behind a test double
  - the publishing rule: each condition in section 9 excludes a window that fails only it, `WS_EX_APPWINDOW` overrides the tool, owned and never activated conditions, a minimised window with a small rectangle is published, a title of only invisible format characters is not, and a window cloaked by the shell is published only when reported on another virtual desktop, a failed desktop query counting as not
  - a Store application frame is credited to its hosted application's process
  - every event kind re-evaluates the whole rule, so a window that gains its title after its create event is published, and a foreground event for an unknown window evaluates it
  - a burst of title changes publishes one update per coalescing interval
  - a minimised target is restored before `SetForegroundWindow`; focus is reported only when the target is then the foreground window and not minimised, so `SetForegroundWindow` returning true for a window still minimised is a failed focus
  - a refused foreground change and an elevated target each return a failed focus with that reason
  - an elevated application's window is published like any other, with the provider's elevated mark set
  - focus is reported when the foreground window afterwards is one the target owns
  - with no right lent, a refused `SetForegroundWindow` returns `foreground_refused`, never focused
- **Done when:** green, plus an author gate: on the author's Windows machine, windows from at least ten applications are found and focused, and a minimised window is restored.

### WE12: Windows search panel

- **Work:** section 13 in full on Windows, with both trigger forms (WD17, WD18).
- **Excluded:** workspace management of any kind.
- **Assumptions to verify:** the rerun of experiment 12 (section 17), including whether the panel can bring itself to the front after a hot key and after a hook double tap; WD17. WD18 is decided (revision 27): Ctrl+Alt+Space by default, and the double tap an opt in for Right Shift.
- **Tests first:**
  - the same view model, detector, configuration, clash table and theme tests as WE9, against the Windows clash table and reading the same theme files
  - a chord refused with 1409 is reported, naming the chord, and no other chord is registered instead
  - only Right Shift is accepted for the double tap; the synthetic Left Control Windows sends with AltGr never resets the detector
  - before sending `focus`, the panel lends the foreground to the process of the Thing's own provider, named by the `providers` result (WD23), and still sends `focus` when lending fails
  - automated accessibility checks through UI Automation
  - token contrast checks for every text size
  - the tray icon's golden images from WE9 pass unchanged on Windows, and the notification area icon shows exactly the renderer's pixels
- **Done when:** green, plus an author gate: the author reaches the tray menu with Win+B and the arrow keys, and summons with Ctrl+Alt+Space and with another configured chord, and, unless section 13 has withdrawn the opt in, with a double tap of Right Shift, searches and focuses entirely by keyboard, then repeats with Narrator, and judges the look.

### WE13: Windows packaging and documents

- **Work:** a per user installer and uninstaller for the daemon, the Windows provider, the CLI, the native host and its registry entries, and the panel, needing no administrator rights; one per user scheduled task with a logon trigger that starts the daemon only, and a repetition trigger with `MultipleInstances` `IgnoreNew` and no execution time limit for the daemon's own recovery; the daemon's supervisor of the window provider, with bounded backoff (WD19, revision 28); the executables unsigned (WD20, revision 26, kept in revision 28); Windows sections in the Part 2 documents.
- **Excluded:** distribution beyond the author's machines.
- **Assumptions to verify:** the rerun of experiment 13 (section 17): the repetition trigger with `IgnoreNew` and `PT0S` restarting a killed daemon, which WD19 rests on; WD20, unsigned for now, kept when revisited after experiments 9 to 13 (revision 28).
- **Tests first:**
  - the installer and uninstaller seen to fail on a planted bad path
  - the installer never requests elevation
  - the daemon opens no network listener on Windows
  - the registered task has a logon trigger and a repetition trigger, starts the daemon only, ignores a new instance while one runs, and has no execution time limit
  - the supervisor starts the window provider again after it is killed and after it exits with a non zero code, with its backoff bounded, and stops it when the daemon stops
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
- on Windows, code signature checks on providers (WD6, T80)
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
- **Permissions:** on macOS, Accessibility, which macOS 27.3 calls System & App Protection Override, and nothing else (WR15). On Windows, no special permission, and never administrator rights or elevation, which follows WR15's intent that tfii asks for nothing beyond what finding and focusing need.
- **MUST:** Accessibility is held by the fewest executables that need it, each under its own identifier, and never by the daemon, which reads and focuses nothing itself. As designed, the one holder is the window provider, to read and raise windows. Before macOS 27.3 the panel is a second, to see the double tap; from 27.3 it needs no grant (section 13). Experiment 3 confirmed the window provider holds it alone when it runs under its own LaunchAgent, and that launching it from the daemon would have attributed the grant to the daemon (WD2).
- **MUST:** on macOS, every executable is signed with the hardened runtime and no entitlements, so no other program's code can be loaded into a holder of the Accessibility grant. The assembly and the installer refuse one that is not (revision 40).
- Each provider can be disabled in configuration.
- **Data:** held in memory only; never written to disk; never logged; what is in private windows excluded by default (section 9); exclusion rules for applications, kinds and URL hosts, those for hosts held by the browser extension as well as the configuration file (revision 47). Thing contents are never collected, only the metadata needed to find and focus them.
- **Telemetry:** none. Nothing about use leaves the machine.
- **Command execution:** none. The protocol has no operation that runs, opens or launches anything (WR1). The panel on macOS opens one fixed page of System Settings when its button is pressed (section 13, The permission window). tfii must never become a general purpose remote control.
- **Accepted risk, to be recorded in SECURITY.md in the author's words until WD6 is settled:** any process running as the same user can read everything tfii lists, and ask it to bring a window or tab to the front, by connecting to the daemon or by running the command line. On macOS that can give it window titles it would otherwise need a permission to read, and on both platforms browser tab titles and addresses. tfii does not stop this today.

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
| WF15 | An application outside an Applications folder cannot be granted Accessibility: tccd cannot resolve its bundle identifier, and System Settings silently lists nothing | Section 15 and WE10: the panel is installed in an Applications folder. From macOS 27.3 it needs no grant (revision 54) |
| WF16 | With Secure Keyboard Entry on, key presses other than modifiers appear not to reach the monitor, so the detector cannot see a letter typed between two taps, and a quick Option and letter chord typed twice could look like a double tap | Resolved (revision 12): accepted as a documented limitation, stated in section 13 and the panel's documentation. Author decision. Since revision 54 keys are counted, not received; whether the count moves while it is on has not been tried, so the limitation stands |
| WF17 | Windows restricts which process may set the foreground window, so a background provider's focus may be refused, as WF8 feared on macOS | Confirmed by experiment 10 (revision 27): a windowless process was refused once the user had moved on, and Windows flashed the taskbar button instead; the same call worked while the process held the right. Section 9: the consumer in front lends the right to the window provider's process alone (WD23, revision 28), and a focus is checked, never assumed |
| WF18 | User Interface Privilege Isolation stops a process without elevation from sending input to, or raising, an elevated process's windows, and may hide those keys from a low level hook (general knowledge, unverified) | Still unverified after experiments 10 and 12 (revision 27): the elevated attempts were refused, but so were the ordinary ones, for the foreground lock, and the elevated keyboard round recorded nothing for a key that recorded nothing elsewhere either. Section 9 reports the failure without refusing up front; the reruns of experiments 10 and 12 (section 17) |
| WF19 | On many Windows keyboard layouts Right Alt is AltGr, used to type characters, so it may be a poor default summon key | Revision 27: a double tap detector must ignore the synthetic Left Control Windows sends with AltGr (section 13). WD18: neither the default nor offered for the double tap; on AltGr layouts AltGr+Space also fires the default chord (section 13) |
| WF20 | Windows keyboards have no Command key; their nearest equivalent, the Windows key, opens the Start menu when tapped alone, and some newer keyboards replace Right Control with a Copilot key | WD18 (revision 27): the Windows keys are not offered for the double tap, and nor is Control, since experiment 12 recorded no Control presses at all, for a reason it cannot tell; Right Shift is offered with the clash warning for JetBrains' double Shift |
| WF21 | The Windows target is a managed work machine. Its policies may refuse unsigned executables, extensions not from a store, per user native messaging hosts and scheduled tasks, and its endpoint security may report a low level keyboard hook as a keylogger. Whether installing tfii there is allowed is the author's to confirm with the machine's owners; tfii sends nothing off the machine (WR3) | Experiment 15 run on 13 December 2026, results held privately by the author; WD18, WD20 and WD22 decided on them (revision 26) |
| WF22 | A browser writes a zero width space (U+200B) into every one of its window titles, so a search for the browser's own name could fail to match them (experiment 9) | Section 7 (revision 27): matching ignores invisible format characters, on both platforms; built by a follow up item |
| WF23 | Task Scheduler's restart on failure restarted neither a program that was killed nor one that exited with a non zero code (experiment 13). That it covers only a task that fails to start is the evaluation's inference, not a result; and the task was started on request, so the logon trigger was not exercised | WD19 (proposed in revision 27, decided in revision 28): the task starts the daemon only, the daemon supervises the window provider, and the daemon's own recovery is a repetition trigger |
| WF24 | `SetForegroundWindow` returned true and made a minimised window the foreground window without restoring it, so the user saw nothing (experiment 10) | Section 9 (revision 27): restore first, and report focus only if the target is then the foreground window and not minimised |
| WF25 | tfii was published with Homebrew, and its releases signed with a certificate of its own, while this specification still ruled out distribution beyond the author's machines and named The Front Buttons' certificate | Resolved (revision 57): section 15, WD12, WD24 and WE10 say what is so |
| WF26 | Held against this specification, the software broke eight of its rules: tabs missing for ten minutes after the daemon had been away, invisible characters not ignored by search, a focus acting on a later summon, a Return acting on an earlier query's results, a menu choice undoing settings edited by hand, `focus` exiting 0 without a focus, unread applications not reported, and on Windows a focus carried out after it was answered as timed out | Resolved (revision 59): the rules are kept, and where they were unsaid they are written down |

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
| Native macOS panel: processor ceiling of 3% of one core at full clock in use (section 13) | T39, author | Yes: 3% at full clock, reading 7 to 9% in Activity Monitor while an arrow key is held, accepted by the author on 25 December 2026. On an Apple M6 a held arrow key takes about 3.5 million cycles a key, 2 to 3% at full clock. At the low clock macOS chooses for such light work it reads 7.6 to 8.5%, from 28 to 32% before |
| Socket directory and file path | WE5 | Yes: `$HOME/Library/Application Support/tfii/socket/tfiid.sock`, accepted by the author on 13 December 2026 |
| Accessibility coverage of windows on other Spaces, full screen and minimised | Experiments 1 and 2 | Yes, macOS 27.2.1: all three are listed and raised |
| Which executable a permission grant attaches to when a provider is launched by the daemon or by its own LaunchAgent, and whether grants persist across rebuilds | Experiments 3 and 4 | Yes: the daemon when it launches the provider; the provider under its own job; grants survive rebuilds |
| Title change coalescing interval | WE7 | No |
| Native messaging manifest locations for each browser on macOS | Plan reading | No |
| Whether focusing a tab from an extension brings the browser to the front | Experiment 5 | No |
| Minimum macOS version | WD11 | Partly: 15, by compiling and by CI's tests on 15 and 26 (revision 56). Experiments 1 to 4, 7 and 8 are not repeated there, and it is marked unverified |
| Hot pink token value and contrast ratios | WE9 | No |
| A key chord registered as a system hot key needs no permission and is not also delivered to the frontmost application (section 13) | Experiment 8 | Yes, macOS 27.2.1, for a chord nothing else binds; a chord bound elsewhere fires both |
| Default double tap interval | Experiment 7 | Yes: 350 milliseconds, from the author's measured 110 to 280 |
| A global event monitor for key and modifier events needs only Accessibility, not Input Monitoring (section 13; WR15 depends on it) | Apple's documentation on global event monitors, experiment 7 | Yes, macOS 27.2.1, by experiment 7 |
| A global event monitor for modifier changes alone needs no permission, and nor does the count of keys pressed (section 13) | Experiment 7, repeated on 30 December 2026 | Yes, macOS 27.3.1, with a test app whose monitor also asked for key presses and was given none. Not on 27.2: with nothing granted, experiment 7's probe on 27.2.1 received only a few changes of Left Command soon after it started, and the count was not tried. Whether macOS shows a prompt when the installed panel starts its monitors is to be seen at the author gate |
| Windows: window enumeration coverage and the publishing rule | Experiment 9 and its rerun | Partly. Run on 15 December 2026, results held privately by the author. Yes for titles without permission, elevated windows included; the author judged the rule's kept list right, with a reservation; no for another virtual desktop and a visible Store application, which wait on the rerun (section 17), and a JetBrains IDE, not opened |
| Windows: WinEvent hooks report every change the publishing rule needs | Experiment 9 and its rerun | Partly. Run on 15 December 2026, results held privately by the author. Yes for title, visibility, minimised, cloaked and foreground changes; create and destroy were counted over every top level window, invisible ones included, and are to be counted for publishable windows only in the rerun |
| Windows: periodic resync interval | WE11, author | Yes: every 5 seconds while the panel is open and every 30 seconds otherwise, accepted by the author on 15 December 2026, experiment 9's longest silence between events being under 30 seconds. The protocol does not tell a provider when the panel is open, so until a provider can be told, 30 seconds applies, which is what the provider does now |
| Windows: focus from a background process, minimised, other virtual desktop, elevated | Experiment 10 and its rerun | Partly. Run on 15 December 2026, results held privately by the author. Yes that a windowless process without the right is refused (WF17) and with it succeeds, and that `SetForegroundWindow` alone neither restores a minimised window nor can be trusted (WF24); no for the lent right (WD23), an elevated target with the right (WF18), a minimised window's restore taking typing, and another virtual desktop, which wait on the rerun |
| Windows: the focus success check's wait | WE11, experiment 10's rerun | Yes: 300 milliseconds, accepted by the author on 15 December 2026, inside the 2 second focus timeout; experiment 10 waited 500 |
| Windows: pipe name and security descriptor | WD15, experiment 11, WE5 | Partly. Run on 15 December 2026, results held privately by the author. Yes for the security descriptor read back, the remote client flag set (no remote client was tried), the refusal of an anonymous and a deny only client standing in for another user (no second real user was tried), the first instance flag, access denied for a held name, and the process token check. WD15 itself, the exact name in `shared/protocol/TRANSPORT.md` and the client's server check were accepted by the author on 15 December 2026 (revision 28) |
| Windows: a low level keyboard hook needs no permission or elevation, and what it misses | Experiment 12 and its rerun | Partly. Run on 15 December 2026, results held privately by the author. Yes, it installed with no permission or elevation and saw Shift and Alt double taps; it saw nothing on the sign in screen; whether it misses keys sent to an elevated application, and Control, are unverified |
| Windows: hot key registration reports a chord already held | Experiment 12 | Yes. Run on 15 December 2026, results held privately by the author. A chord another program holds, and the system's own chords, are refused with 1409; a chord an application uses only inside itself registers and is then taken from every application |
| Windows: default summon trigger, clash table and interval | WD18, experiment 12 | Yes, except the front application's share. Run on 15 December 2026, results held privately by the author. Ctrl+Alt+Space, decided by the author on 15 December 2026; the clash table refuses the chords the system holds and warns for Alt+Space, Ctrl+Space and Ctrl+Shift+Space; the double tap interval stays 350 milliseconds. Whether the front application also acts on a chord, and whether the panel can take the foreground after a hot key or a hook double tap, wait on the rerun |
| Windows: per user scheduled task restarts a killed process without administrator rights | Experiment 13 | No, it does not. Run on 15 December 2026, results held privately by the author. The task registered without administrator rights and started on request (the logon trigger was not exercised), but restart on failure restarted neither a killed program nor one that exited with a non zero code (WF23) |
| Windows: a repetition trigger with `MultipleInstances` `IgnoreNew` and no execution time limit (`PT0S`) starts a killed daemon again within the interval and leaves a running one alone | Experiment 13's rerun (E3) | No, until the rerun: the interval, 5 minutes, accepted by the author on 15 December 2026 |
| Windows: the daemon's backoff when starting the window provider again | WE13, author | Yes: doubling from 1 second to at most 60 seconds, accepted by the author on 15 December 2026, starting again from 1 second after a run of 60 seconds, so a provider that fails at once is never started in a tight loop |
| Windows work machine: which of unsigned executables, store free extensions, per user native messaging hosts, scheduled tasks and low level keyboard hooks its policies allow, and what endpoint security reports | Experiment 15 | Run on 13 December 2026; results held privately by the author, and not recorded here. WD18, WD20 and WD22 were decided on them |
| Native messaging host registration on Windows for Edge, Chrome and Firefox | Plan reading, experiment 14 | No |
| What each browser's tab strip exposes through the Accessibility API and UI Automation, private window detection, change notifications, and the cost in the browser | Experiments 16 and 17, WD22 | No longer needed: WD22 chose the extension bridge on 13 December 2026, and the accessibility tab source is not built. Experiment 16 is in the Plan record; experiment 17 was run on 13 December 2026, its results held privately by the author |
| Minimum Windows version | WD11 | No |
| Crate, generator and toolchain versions | Plan, datum 0.13 | No |
| Reference implementations exist at the exact paths in the datum | Plan | No |

**The fuck is it?**

If it's already open, you should be able to find it.
