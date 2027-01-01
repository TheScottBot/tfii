# Security: tfii-panel-windows

The panel is a consumer of the daemon's protocol and owns nothing else. What is
built so far has these trust boundaries:

- **The pipe.** Before it sends anything the client checks that the pipe's owner
  and its server's process are the user's own, and it connects at the
  identification level (section 11).
- **The daemon's lines.** Each is bounded, and decoded by generated types that
  refuse unknown and repeated keys.
- **Provider text.** Shown through the shared displayable text rule.
- **Theme files.** An unknown, missing or malformed token is refused.

It needs no administrator rights. The repository's SECURITY.md has the rest.
