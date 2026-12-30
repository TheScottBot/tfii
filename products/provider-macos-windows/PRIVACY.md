# Privacy: tfii-provider-macos-windows

It reads each regular application's window titles, the application's name
and bundle identifier, and what it needs to raise the window again. It never
reads a window's contents and holds nothing on disk. Titles go to the daemon
over the socket and nowhere else; its log never holds one. A known browser's
window is sent without its title, which is the page in front.

An application macOS does not let it read is sent by its name and bundle
identifier alone. How many there are is in the provider's status; which they
are is in no log.

The Accessibility permission, System & App Protection Override from macOS
27.3, is for exactly this: reading the titles and raising the windows. The repository's PRIVACY.md has the rest.
