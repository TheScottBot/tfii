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

**Author's decision:** awaiting the author, at the WE10 gate. The gate itself,
the double tap summoning the panel after a reboot, needs Start at login
chosen once from the panel's menu after installing.

**Covering test:** `test_install_places_everything_and_loads_every_launch_agent`
in `tests/test-packaging.sh` checks both LaunchAgents carry `RunAtLoad` and
are bootstrapped into `gui/UID`. The panel's Start at login menu item is
covered by its own tests against a `LoginItemControl` double
(`PanelCoordinatorTests.swift`); the real `SMAppService` registration is
checked by hand at the WE10 gate.
