# Security: browser-bridge

- **Who may start the host.** A browser passes the caller's identity; the
  host refuses to start for any extension id but the ones in
  `bridge-values.json`. Any program can pass the same, so on macOS a host
  signed with a certificate also asks macOS what started it, and runs only for
  Edge, Chrome or Firefox, in any release channel, as signed by Microsoft,
  Google or Mozilla. It refuses a shell, a parent that has ended and one that
  has become another program since. Whoever builds tfii can add other browsers
  (`mise run browser:add`): they are compiled in, so the signature covers them,
  and the host reads no list when it runs. What that cannot stop is in the
  repository's SECURITY.md. A host without a certificate checks only
  the arguments, and its start line says `browser_signature_checked` false.
- **What that does not stop.** A program can start the real browser with a
  profile it controls, or change the browser's manifest so the browser starts
  it in the host's place; it can then become the genuine host, with input of
  its own.
- **The extension's messages.** Each native message is bounded at 1 MiB
  before it is read, and everything it carries is checked against the
  generated protocol types before it reaches the daemon.
- **What the extension may touch.** Only the `tabs`, `nativeMessaging` and
  `storage` permissions: no page content, no host permissions, no scripts in
  pages.
- **The extension's own settings.** The hosts it never reports, and whether
  private windows may be, are held in its own storage. The configuration file
  and the native host's messages can add to what is left out and never take
  from it: private windows need both to allow them. So a program that changes
  the file, or stands in for the native host, does not get what the extension
  leaves out. Nothing is reported until the settings are read, and ones that
  cannot be read report nothing but that. Settings that were never saved, or
  were wiped, are the defaults: no host left out, private windows left out.
- **How much is shared.** The options page can hold back all but the site of
  each address, or the address altogether. The cut is made in the extension,
  the native host and the configuration file have no say in it, and a stored
  choice that cannot be read reports nothing, never everything.
- **What that does not do.** It limits what there is to take. It does not
  stop another program of the same user from reading what is sent. On Windows
  such a program may be able to alter the extension's storage; whether
  macOS's protection of other applications' files covers it was not tested.
  An unpacked extension's own files can be changed as well.
- **The options page.** Its script and style are the extension's own, none
  inline and none from elsewhere, and hosts are shown as text, never as
  markup. The background answers only the extension's own pages, takes no
  message from them, and the page reads what it is sent strictly.
- **What leaves the browser.** Unless less is chosen, titles, and URLs cut
  before their first `?` or `#`, with no user name or password. The cut is made in the extension, so it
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

The repository's SECURITY.md has the rest, including when a process of the same
user can still connect under the enabled id `browser-bridge`.
