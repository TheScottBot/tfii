# Security: tfii-provider-macos-windows

The provider holds the Accessibility permission, which lets it read every
application's windows and raise them, so it is kept to exactly that: it
reads window titles, roles and frames, and performs the raise and the
unminimise a focus needs (WR7). It uses no private interface. It talks only
to the daemon's socket, as an ordinary provider, and every value it sends is
bounded by the schema. The `unsafe` blocks it needs to call the platform are
listed and explained where they are (section 3).

From macOS 27.3 a person may allow it some applications only. It then reads
those alone, and brings any other to the front without reading it. It asks
macOS for the permission only when its LaunchAgent tells it to; macOS and the
person decide.

It runs under its own LaunchAgent so that the grant attaches to it and not to
the daemon (experiment 3). The repository's SECURITY.md has the rest.
