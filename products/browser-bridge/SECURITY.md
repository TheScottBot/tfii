# Security: browser-bridge

- **Who may start the host.** A browser passes the caller's identity; the
  host refuses to start for any extension id but the ones in
  `bridge-values.json`.
- **The extension's messages.** Each native message is bounded at 1 MiB
  before it is read, and everything it carries is checked against the
  generated protocol types before it reaches the daemon.
- **What the extension may touch.** Only the `tabs` and `nativeMessaging`
  permissions: no page content, no host permissions, no scripts in pages.
  Private windows are left out unless the configuration file enables them.
- **What leaves the browser.** Titles, and URLs cut before their first `?` or
  `#`, with no user name or password. The cut is made in the extension, so it
  holds whatever receives them; it does not stop another program of the same
  user from reading what is sent. Paths are sent, tokens in them included.
- **The configuration file.** A trust boundary (section 22): the host reads
  it strictly, refuses rather than repairs, bounds its size, its rule count
  and each rule's length, opens it without waiting and reads only a regular
  file, and keeps the last good settings when it is refused, across hosts
  through `configuration.last-good.json`, written whole with its user's
  permissions alone. The extension reads the host's settings message as
  strictly, and a rule it cannot read as a host matches nothing.
- **Its lifecycle.** The browser starts and stops the host; tfii never does,
  and its session ending is not counted as a failure (section 15).

The repository's SECURITY.md has the rest, including that any process of the
same user could connect under the enabled id `browser-bridge`.
