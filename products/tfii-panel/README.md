# tfii-panel

The macOS search panel (specification section 13, WE9): a Swift AppKit app
that is a pure consumer of the daemon's protocol. It is summoned by a double
tap of Right Command (or the configured trigger), by the link
`tfii://summon`, or from its tray icon's menu.

## Building

The tray icon is drawn by the Rust crate `shared/rust/tfii-tray-icon`, the
drawn panel's frames by `shared/rust/tfii-drawn-panel`, and provider text is
made safe to show by `shared/rust/tfii-displayable-text`, all through the
C ABI of `shared/rust/tfii-drawn-panel-ffi`, linked as a static library. SwiftPM cannot run cargo, so the library is built first, by a script,
before any `swift build` or `swift test`:

```sh
sh products/tfii-panel/scripts/build-rust-library.sh
cd products/tfii-panel
swift build -Xswiftc -warnings-as-errors
swift test
```

The script first removes everything Swift has compiled when the C headers
differ from those of the last build in `.build`, or none are recorded, since
SwiftPM does not compile a Swift file again when only a header changes, and
an object built against an older structure crashes. It keeps the headers it
saw in `.build/tfii-drawn-panel-ffi/headers-of-the-last-build`.

The script builds with `cargo build --locked` and copies only the static
library into `.build/tfii-drawn-panel-ffi/` here, named for its profile:
`libtfii_drawn_panel_ffi_debug.a` by default, and
`libtfii_drawn_panel_ffi_release.a` when given `release`, for the app bundle.
`Package.swift` searches that one folder. SwiftPM's default build system
ignores a configuration condition on linker settings (both search paths and
linked libraries reach every link), so the profile is chosen by import:
`TrayIconRenderer.swift`, and `ProviderText.swift` in the model, import
`CTfiiDrawnPanelFFIDebugLink` in a debug build and
`CTfiiDrawnPanelFFIReleaseLink` otherwise, and each of those module maps
links only its own library.

For T10, and any release build: build both libraries, then run

```sh
sh products/tfii-panel/scripts/check-release-link.sh
```

which links the release build with the debug library hidden (it must link)
and with the release library hidden (it must not), so a release app that
would carry the debug library fails the check.

The C headers, `tfii_drawn_panel_ffi.h` for the tray icon,
`tfii_drawn_panel.h` for the drawn panel and `tfii_panel_rules.h` for the
displayable text rule, are read in place from
`shared/rust/tfii-drawn-panel-ffi/include` through the module map in
`Sources/CTfiiDrawnPanelFFI`, so there is no second copy of them.

`swift run TfiiPanel` starts the panel without a bundle, which is enough to
see it work, but the summon link and Start at login need the installed `.app`,
and so does the Accessibility grant the double tap needs before macOS 27.3
(WF15). `packaging/macos/assemble-release.sh` builds that bundle, `tfii.app`
(WE10), from `AppBundle/Info.plist`, which declares
the `tfii` scheme, the identifier `io.github.thescottbot.tfii-panel` (WD12)
`LSUIElement` and the icon file `AppIcon`, and copies in the resource bundle
`TfiiPanel_TfiiPanelModel.bundle` that SwiftPM builds beside the executable
and the app icon, `AppIcon.icns`, drawn from the tray icon at build time
(`packaging/macos/make-app-icon.sh`).

For T10: the themes and the font are found through `Bundle.module`, which in
an app looks for `TfiiPanel_TfiiPanelModel.bundle` in the app's
`Contents/Resources`. The bundle must be copied there, whole; without it the
panel cannot load its built in themes or JetBrains Mono.

## Layout

- `Sources/TfiiProtocol`: the protocol's types, generated from
  `shared/protocol`.
- `Sources/TfiiPanelCore`: the trigger parser, the double tap detector, the
  native panel's geometry and the theme format, with no AppKit.
- `Sources/TfiiPanelModel`: everything the panel decides, with no AppKit: the
  daemon client over the Unix socket (Network.framework, no Rust), the view
  model, the summon link, the tray menu as data, provider text made safe to
  show through the Rust library's displayable text rule, the settings and the bundled
  resources (`Themes` and `Fonts` are links to `shared/theme` and
  `third_party/jetbrainsmono`, IMPLEMENTATION_DEVIATIONS.md DP1).
- `Sources/TfiiPanelInterface`: AppKit only: the panel window, the tray icon,
  the trigger monitors, Start at login, the permission window and the application
  delegate.
- `Sources/CTfiiDrawnPanelFFI`: the module map declaring the Rust library's C
  ABI; `Sources/CTfiiDrawnPanelFFIDebugLink` and
  `Sources/CTfiiDrawnPanelFFIReleaseLink` each link one profile's library.
- `AppBundle/Info.plist`: the app's information property list for WE10.

## The drawn panel

The setting `panel_style` chooses the native panel or the drawn one (section
13, WD21). The choice is made at each summon, in `PanelStyleChoice`, and
`PanelPresenterRouter` keeps it until the panel is dismissed, so a change
takes effect at the next summon. While VoiceOver runs the native panel is
shown, with a notice saying why. The drawn panel (`DrawnPanelController`) is
a borderless non activating panel whose one layer shows a frame drawn by the
Rust renderer from the view model and the theme. Typing comes through
NSTextInputClient, so dead keys, input methods, dictation and the character
viewer work; Command V pastes, each line break as a space. The theme's font
and CoreText's cascade list for it are mapped, never read whole, and CoreText
is asked for a font for any character none of them draws. The search field,
the count, the list and its rows, and each notice are accessibility elements
placed where the frame drew them, and the count and a moved selection are
announced. On dismissal the frame, the renderer's glyph images and
background, the icons and the mapped fonts are released. If the drawn panel
cannot draw a frame for any reason, such as when its font's file cannot be
read, the native panel is brought up first and the drawn panel hidden after,
so the panel never vanishes; the reason is shown as a notice and logged by
its category, and the native panel is used at each summon until a panel
style is chosen again, when the drawn panel is tried afresh. An edit that
would make the query longer than the protocol's 512 characters, such as a
long paste or composition, is refused whole: the query and its results stay,
and the notice is the one the native panel shows for such a query. An input
method's replacement range is honoured while composing and committing, so a
reconversion replaces the text it names; a range that would split a
character, such as one half of an emoji's surrogate pair, is widened to
whole characters first. Reconverting a word within the query underlines only
that word, and the caret, and with it the input method's candidate window,
stands at the word's end. In a right to left query the caret stands at the
left, the query's logical end. Notices that need more lines than the list
holds end in an ellipsis, whether the cut falls within a notice or between
two. A fault caught inside the renderer is returned as its own status, never
crossing into the app; the frame it was drawing is discarded, since the
destination may already hold part of it.

The renderer's bounds (WE14), on an Apple silicon Mac with the renderer
optimised, as both the release build and the workspace's development profile
build it, are checked by `tests/drawn_panel/totality.rs` in
`shared/rust/tfii-drawn-panel` with adversarial text (alternating directions
and fonts, one unbroken word, line breaks, piled combining marks) in 200 rows
and 32 notices, each the longest allowed:

- Time, on an Apple silicon Mac, checked by the pre-push checks (CI's
  shared runners and other hosts are held only to the 10 s bound that shows
  a frame finishes): any frame of
  a built in theme at 100% or 200% within 100 ms (the
  worst measured is about 45 ms); for the largest valid theme at 300%, the
  first frame within 2 s and later frames within 250 ms (the worst measured
  first frame is about 720 ms). The one exception is a theme whose
  `row_pitch` is far below its own detail line, so that its lines overlap: it
  can show 180 rows, and each of its frames at 300% is within 2 s (the worst
  measured is about 1.4 s). A first frame is slower because it draws the
  background, whose glow is blurred over the whole frame; later frames copy
  it. Shaping plans are kept for the frame, and text is fitted to its width
  by a search that tries short pieces first, so neither text that changes
  direction or font at every character nor a long title costs more than a
  few shapings of its visible part.
- Memory: a frame is at most `PanelRenderer::maximum_frame_bytes()`, 411,519,472
  bytes for the largest valid theme at 300%; between frames the renderer
  holds at most that again for the background and 16 MiB of glyph images
  (`maximum_held_bytes()`); and while a first frame is drawn the glow's
  working memory, one value a pixel, is the third part of
  `maximum_memory_bytes()`, 1,252,393,576 bytes in all. Thyme at 200% holds
  about 13 MB while shown, and nothing once hidden.

## The daemon

The panel connects to `~/Library/Application Support/tfii/socket/tfiid.sock`,
says hello as a consumer, and keeps one session: searches and focuses are
made one at a time with a 6 second deadline (a focus has 2 seconds in the
daemon), the change feed is followed to refresh results, and providers are
listed every 30 seconds for the tray's status line.

When there is no daemon, the panel waits for it as a provider does
([TRANSPORT.md](../../shared/protocol/TRANSPORT.md), section 3): it watches
the socket's directory, in which the socket's name appears only once the
daemon is listening, and connects when that changes. A look every 30 seconds
stands behind this for a change that was never told. When a connection that
lasted ends, the panel tries again at once, and waits if a stale socket
refuses. The panel and the tray say at once that the daemon is unreachable,
and why, but a start or a restart that the panel follows writes nothing
about waiting. An absence is written once, as `daemon_unreachable` with its
reason, when it has lasted 30 seconds, and again only if the reason changes to
one not yet written for it; a search or a focus that finds no daemon still
writes its own `daemon_unreachable`.

A daemon that listens but does not accept within 2 seconds, because it hangs
or its listen queue is full, counts as absent. Nothing in the directory
changes when it mends, so it is met at the next 30 second look, or at once by
the next search or focus.

A daemon that is there but drops the connection or refuses the hello changes
nothing in the directory when it mends, so it is tried again after 1, 2, 4,
8, 16 and then every 30 seconds, starting again from 1 second after a
connection has lasted 10 seconds (`lastingConnection`, to confirm at the WE9
author gate). A change to the directory, which means a new daemon, ends such a
wait early, but never sooner than 1 second after the last daemon was reached,
so a daemon crashing in a loop is met at most once a second.

After a reconnection, and after the change feed lagged and was subscribed
again, the panel searches again, since changes may have been missed. A line the
daemon sends that the panel cannot use is logged by category (undecodable,
oversized, unexpected response or message) with its size, never its text; an
oversized one ends the connection, which is logged as
`daemon_connection_ended`, and the panel says so. A socket path too long for a
Unix socket, or none because `HOME` is not set, is refused before connecting
and logged once as `socket_path_refused`, apart from a daemon that is not
running. The path cannot change while the panel runs, so it does not wait or
try again, except when a search or a focus asks. A socket another user owns
is not connected to; that is logged as `server_user_mismatch`, and tried
again as any refusal is.

## Settings

Settings are kept in the app's user defaults (domain
`io.github.thescottbot.tfii-panel` once bundled) until the configuration
file's format is settled (IMPLEMENTATION_DEVIATIONS.md DP2): `summon_trigger`
(such as `double right-command` or `option+space`),
`double_tap_interval_milliseconds` (100 to 1000), `theme`, `panel_style`
(`native` or `drawn`), `show_in_tray`, `last_warned_trigger`,
`login_question_asked` and `permission_explained`. User themes are read from
`~/Library/Application Support/tfii/themes/*.json`, at most 64.

## Start at login

The installer changes no login setting (packaging/macos
IMPLEMENTATION_DEVIATIONS.md DM1), so on its first launch, when Start at
login is plainly off, the panel asks "Start tfii at login?", with Start at
login as the default button and Not now beside it. A yes registers the
app exactly as the tray menu's Start at login does: a failure is shown as the menu shows one, and the menu's tick
follows the result. The setting `login_question_asked` is set once the
question is answered or closed, and at launch without asking when Start at
login is already on, so it is never asked again; if the app quits while the
question is open, it is asked at the next launch. While Start at login's
state is unknown, such as while it awaits approval in System Settings or
when the panel is not running as an installed app, nothing is asked and the
setting is left as it was, so a later launch asks once the state is off.
The question is a window of its own, asked after the trigger is installed, so the trigger, the link
and the tray work while it is open. The app is brought to the front for it,
since an agent app is not active at launch; Return chooses Start at login,
Escape Not now, and VoiceOver reads the window's title, question and
buttons. The decision is `PanelCoordinator.askAboutStartAtLoginIfNeverAsked`
in `TfiiPanelModel`, and the window `LoginQuestionWindow`.

## The permission window

The panel needs no permission from macOS 27.3, but the window provider does, and
macOS shows several red warnings before giving it. `PermissionWindow` explains
them first: what the permission is for, where to click, what tfii does, and what
Choose Apps does. Before macOS 27.3 its text is shorter and names Accessibility.

It opens by itself once, the first time the daemon says that the provider
`macos-windows` lacks the permission, for every app or for some, and after the
question about Start at login if that is open. `permission_explained` is set as it
opens, so it does not come back at a later launch even if the app quits while it
is open. After that, "Choose what tfii can see…" in the menu opens it, and is
there only while the permission is missing. Chosen while the question about Start
at login is open, it opens once that is answered.

Open System Settings opens the page with the permission, the one address the panel
ever opens (specification, section 13), and leaves the window open, since its
steps are for that page. Return presses it. Not Now, Escape or the close button
closes the window. It closes by itself once the provider reports itself healthy,
which it does not while some apps are refused. If the page cannot be opened, the
menu and the panel say so. With the menu bar icon hidden, the window still opens
once, but there is no menu to open it from again. The decisions are in
`PanelCoordinator`, and the words in `PermissionExplanation`.

## Known limitations

- Secure Keyboard Entry does not stop the summon, because modifier changes
  still reach the monitor. Whether macOS counts the keys pressed while it is on
  has not been tried, so a letter typed between the two taps may go unseen
  (WF6, WF16).
- From macOS 27.3 the double tap needs no permission (tried on 27.3.1 with a test
  app). Before it, macOS gives modifier changes only to an app allowed
  Accessibility (seen on 27.2.1, experiment 7), so there the panel watches the
  grant and says while it is missing. `MacOSPermission` is
  the one place that tells the versions apart. The tray menu, the link and a
  chord need no permission on any version.
- Before 27.3 macOS's count of keys pressed has been seen to move in CI, on
  15.8.3 and 26.7.3, and not yet by hand (IMPLEMENTATION_DEVIATIONS.md DP4).
- The panel is told of modifier changes only, and reads macOS's count of keys
  pressed with each (`DoubleTapWatch`). The count does not say when a key was
  pressed. So a key pressed just after the second release can hide the double
  tap, and so can typing just before it when the panel was busy and read the
  count more than 30 milliseconds late. macOS does not count the repeats of a
  held key, so a double tap while another key is held down summons.
- A chord another application also binds is delivered to both; this cannot be
  detected at registration (experiment 8), so the clash table warns instead.
- The drawn panel style is WE14's. Until then choosing it shows the native
  panel with a notice saying so.
- The System theme follows the platform's colours, light and dark, Increase
  Contrast and the accent, but strengthens each one that falls short of AA
  by the least change that meets it, so it can look a little stronger than
  other applications: in light the secondary and dim text are the same grey,
  and the outline and divider are a mid grey (IMPLEMENTATION_DEVIATIONS.md
  DP3, resolved 13 December 2026).
- Whether the window becomes key when summoned is checked on the window
  itself, and a summon of a panel already shown but without focus asks for
  focus again. Tests cover that decision with a window double, since a test
  runner has no active app; that the real panel takes typing after a summon
  by the link or the trigger, while already shown behind another window, is
  confirmed on the Mac at the author gate. If it does not, the panel says
  so and logs `panel_focus_not_taken`.

## Tests

`swift test` runs every suite. `TfiiPanelModelTests` drives the client, the
view model, the link, the tray menu, the settings and the resources against
doubles and a real Unix socket. `TfiiPanelInterfaceTests` checks the panel's
accessibility (every element has a role and a label, rows read their whole
content, the result count is announced, notices carry a symbol and text),
the tray menu and status item, the tray icon's pixels against the Rust
crate's golden images through the C ABI, contrast at run time in light and
dark, and the information property list.
