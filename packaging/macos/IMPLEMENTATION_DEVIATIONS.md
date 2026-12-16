# Implementation deviations: macOS packaging

Every departure in `packaging/macos` from a contract, from the project
specification (`docs/SPECIFICATION.md`), or from the engineering datum. Each
entry gives the rule, what is done instead, the reason, the author's decision
and the covering test.

## DM1: the installer does not turn on the panel's login start

Recorded 14 December 2026.

**Rule departed from:** WE10, Work: "an installer that places the panel in an
Applications folder, the native messaging manifests and every LaunchAgent,
and enables login start".

**What is done instead:**

- The installer turns on login start for everything launchd starts: the
  daemon and the window provider each get a LaunchAgent with `RunAtLoad`,
  loaded into the user's domain, so both start at every login (section 15).
- The panel's login start is left to the panel's own Start at login, in its
  menu bar menu (section 13), which registers the app with
  `SMAppService.mainApp`. The installer prints this as a step for the user,
  and the uninstaller says a Login Items entry may remain.
- The panel asks once, on its first launch, "Start tfii at login?" (T27),
  when Start at login is plainly off. A yes registers it through that same
  Start at login; Not now, or closing the question, registers nothing. The
  setting `login_question_asked` keeps it from asking again, and is set
  without asking when Start at login is already on. While the state is
  unknown (awaiting approval, or not an installed app) nothing is asked or
  set, so a later launch asks once the state is off.

**Reason:**

- `SMAppService.mainApp` registers the app that calls it, so only the panel
  can register itself. The installer could do it only by launching the
  installed panel with an argument that makes it register and quit. That
  adds a launch mode to the panel for the installer's sake, and runs a
  freshly placed, possibly not yet granted, app from a shell script.
- Registering a login item is a change to the user's login settings: macOS
  announces it with a notification and may ask for approval in System
  Settings. The installer's rule is that it never changes a system setting
  on the user's behalf, which is why it also leaves every privacy grant to
  the user.
- A LaunchAgent for the panel would start it at login, but macOS then shows
  it under the LaunchAgent's executable rather than as the app, and the
  panel's own Start at login would report a state that does not match.
- The automated tests cannot exercise either route: they use a stand in
  panel and a fake launchctl, and must never touch the real login items.

**Author's decision:** accepted, 16 December 2026, with one addition: the
panel asks once, on its first launch, whether to start at login, and
registers itself only on a yes (T27). The installer still changes no login
setting. The WE10 gate, the double tap summoning the panel after a reboot,
needs that yes, or Start at login chosen from the panel's menu.

**Covering test:** `test_install_places_everything_and_loads_every_launch_agent`
in `tests/test-packaging.sh` checks both LaunchAgents carry `RunAtLoad` and
are bootstrapped into `gui/UID`. The panel's Start at login menu item is
covered by its own tests against a `LoginItemControl` double
(`PanelCoordinatorTests.swift`), and the first launch question by
`LoginQuestionTests.swift` in the panel's model tests, against that double,
a settings double and a question double (asked once, never when already on,
not while the state is unknown but once it is off, a yes registers, Not
now and a closed question register nothing, a failure is reported as the
menu reports it, and the answer is remembered across launches), with `LoginQuestionWindowTests.swift` in its interface tests for
the window's buttons, keys and labels, never shown on the screen. The real
`SMAppService` registration, and the question coming to the front at the
first launch, are checked by hand at the WE10 gate.

## DM2: an app icon file, and the background executables in app bundles

Recorded 14 December 2026 (T10b).

**Rules departed from:**

- Section 13, Tray icon: "No icon file is shipped." That rule is about the
  tray icon, which is still drawn at run time; an app icon is a separate
  artefact, but the wording read alone would forbid any icon file.
- WE10, Work: "executable names chosen so each System Settings entry is
  recognisable, since bare executables are listed by file name (WF14)", and
  the uninstaller's grants "for bare executables". The daemon and the window
  provider are no longer bare executables.

**What is done instead:**

- `make-app-icon.sh` makes `AppIcon.icns` at build time from the tray icon's
  own renderer, in the Thyme theme's colours, active, through the example
  `app_iconset` of `shared/rust/tfii-tray-icon` and `iconutil`. It is never
  committed. The panel's `Info.plist` names it as `CFBundleIconFile`, and
  the release places it in `tfii.app/Contents/Resources`.
- `tfiid` and `tfii-provider-macos-windows` each run from a minimal app
  bundle, `EXECUTABLE.app` in `~/Library/Application Support/tfii/bin`,
  holding the executable, an `Info.plist` and the icon, signed whole with the
  same identity and the same WD12 identifier. `CFBundleName` is the
  executable's name, so each System Settings entry keeps the name it had
  (WF14's aim holds). The LaunchAgents run the executable inside the bundle,
  so launchd still launches the provider as its own job and WD2's grant
  attribution is unchanged. `tfii` and `tfii-browser-native-host` stay bare.
- The installer removes the bare copies an earlier install left, and the
  uninstaller removes both the bundles and any bare copies.

**Reason:** System Settings, General, Login Items and Extensions lists a
LaunchAgent whose executable is bare with the generic icon of an executable;
the author asked for the interrobang there and on the panel. A LaunchAgent's
executable inside an app bundle is shown by that bundle. WD12's designated
requirement, identifier and certificate leaf (WF7), is the same for the
bundle, so a release signed with the certificate keeps its grants across
rebuilds as before. The one cost: macOS keeps a grant for a bare executable
against its path, so the provider's Accessibility grant made before this
change must be made again once, as `docs/TROUBLESHOOTING.md` says.
`AssociatedBundleIdentifiers` is not used: Apple documents it as requiring
the Team Identifier of the LaunchAgent's executable to match the app's, and
the self signed certificate has no team (packaging README).

**Author's decision:** accepted, 14 December 2026, as checked by eye on a
real install: Accessibility and Finder show the interrobang; Login Items and
Extensions still shows the generic icon, which only a parent app (a Team ID,
or registration by the app, T10c, decided against) would change. The one
time grant after upgrading was made.

**Covering tests:** in `tests/test-packaging.sh`,
`test_assembly_wraps_each_background_executable_in_an_app_bundle`,
`test_assembly_gives_the_panel_the_app_icon`,
`test_the_app_icon_holds_every_size_the_renderer_draws`,
`test_every_launch_agent_is_a_valid_property_list_in_the_user_domain`,
`test_an_install_over_the_former_layout_replaces_the_bare_executables` and
`test_uninstall_removes_an_install_of_the_former_layout`; in
`shared/rust/tfii-tray-icon/tests/tray_icon/app_icon.rs`, the iconset's
names and sizes and PNG files decoding to the renderer's exact pixels;
`InfoPropertyListTests.testTheIconFileIsTheAssembledAppIcon` for the panel.
