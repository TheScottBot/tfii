# Security: tfii

The client trusts nothing a provider wrote: titles and other provider text
are stripped of terminal control characters before they are printed for
people, so a tab title cannot rewrite the terminal (section 12). It reaches
the daemon only through its socket, as an ordinary consumer, and `summon`
opens one fixed link and nothing else. It needs no permission. The
repository's SECURITY.md has the rest.
