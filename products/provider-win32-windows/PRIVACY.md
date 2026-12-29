# Privacy: tfii-provider-win32-windows

It reads each top level window's title, styles, owner, rectangle, cloak and
process id, and for each process with a published window, the path of its
executable, that file's `FileDescription`, and whether its token is
elevated. It never reads a window's contents, injects nothing into another
process, and holds nothing on disk. Titles and names go to the daemon and
nowhere else; its log never holds one. A known browser's window is sent
without its title, which is the page in front. The repository's PRIVACY.md
has the rest.
