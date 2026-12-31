# Security: tfii-panel

The panel is a consumer of the daemon's protocol and owns nothing else. Its
own trust boundaries:

- **The summon link.** `tfii://summon` can be opened by any web page or
  application, so it carries nothing: any other host, a path, a query, a
  fragment, a variant in case or an oversized link is refused, and counted by
  category without its text. It can only show the panel.
- **The daemon's lines.** Each is bounded, decoded strictly, and refused by
  category with its size, never its text; an oversized one ends the
  connection. A socket path too long for a Unix socket is refused before
  connecting.
- **Provider text.** Titles are shown with the characters that could
  disguise or reorder what follows them removed.
- **User themes.** Read from the user's own folder, at most 64, with every
  token checked; a bad one is refused and the last good theme kept.

It opens one thing (WR1): the button Open System Settings in its window about the
permission opens the page of System Settings that holds it. The address is a
constant, never made from a title, a setting or a link, and nothing but the
button opens it.

Its monitors ask macOS for modifier changes only, never key presses, which a test
guards. From macOS 27.3 it needs no permission. Before macOS 27.3 the double tap
needs Accessibility, held under the panel's own identifier,
`io.github.thescottbot.tfii-panel` (WD12). The repository's
SECURITY.md has the rest.
