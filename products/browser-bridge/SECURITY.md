# Security: browser-bridge

- **Who may start the host.** A browser passes the caller's identity; the
  host refuses to start for any extension id but the ones in
  `bridge-values.json`.
- **The extension's messages.** Each native message is bounded at 1 MiB
  before it is read, and everything it carries is checked against the
  generated protocol types before it reaches the daemon.
- **What the extension may touch.** Only the `tabs` and `nativeMessaging`
  permissions: no page content, no host permissions, no scripts in pages.
  Private windows are left out.
- **Its lifecycle.** The browser starts and stops the host; tfii never does,
  and its session ending is not counted as a failure (section 15).

The repository's SECURITY.md has the rest, including that any process of the
same user could connect under the enabled id `browser-bridge`.
