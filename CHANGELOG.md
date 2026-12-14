# Changelog

Per tag, as the engineering datum's Stage three asks: the contract digest
built against, every change to shared code since the previous tag, and which
author gates were cleared at which commit. Each product's CHANGELOG.md holds
its own entries.

## Unreleased

No tag yet. Built so far against the protocol schema in
`shared/protocol/tfii-protocol.schema.json`, frozen at WE5 on 13 December
2026 (spec revision 23).

- The workspace, repository checks and continuous integration (WE1).
- The protocol schema, its generated Rust, Swift and TypeScript types and
  the bounded codec (WE2).
- The registry and search (WE3, WE4), the daemon's socket server, the client
  library and the provider contract suite (WE5), with filtered subscriptions
  (revision 22).
- The command line client (WE6), the macOS window provider (WE7), the browser
  bridge (WE8), the macOS panel (WE9) and the drawn panel (WE14).
- macOS packaging: the release build, signing per WD12, the LaunchAgents, an
  installer and uninstaller, and these documents (WE10).
- A wait for the daemon in the client library, `tfii_client::daemon_wait`
  (`wait_for_daemon`, `connect_waiting` and their reporting forms), which a
  provider uses to retry a missing or refused socket with bounded backoff
  (T10a), and `DaemonDouble::endpoint_in` in the provider contract suite.
- An interrobang app icon for the panel and for the daemon and the window
  provider, which now run from app bundles of their own so System Settings
  shows the icon beside them; the provider's Accessibility grant must be
  made again once after upgrading (T10b, deviation DM2 in
  `packaging/macos`).
- Test runs leave nothing behind: every child a Rust test starts is stopped
  when the test fails, the packaging tests end on a signal, the panel's
  interface tests show nothing on the screen, and the checks stop and fail a
  test stage that leaves a process running from its build folders (T21).

No author gate is cleared yet; TESTING.md lists those outstanding.
