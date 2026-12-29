# Privacy: tfii-provider-macos-windows

It reads each regular application's window titles, the application's name
and bundle identifier, and what it needs to raise the window again. It never
reads a window's contents and holds nothing on disk. Titles go to the daemon
over the socket and nowhere else; its log never holds one. A known browser's
window is sent without its title, which is the page in front.

The Accessibility permission is for exactly this: reading the titles and
raising the windows. The repository's PRIVACY.md has the rest.
