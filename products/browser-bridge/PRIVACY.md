# Privacy: browser-bridge

The extension reads each normal window's tabs: title, and the URL for web
pages only (DB7), with what is needed to focus the tab again. It never reads
a page's contents, and leaves out every private window unless the
configuration file enables them, and every tab on a host the file excludes
(`shared/configuration/README.md`); it reports nothing until the native host
has given it those settings. It sends this only to the native host, which sends it
only to the daemon; neither keeps anything, and the host's log holds event
names and categories only, naming a refused host rule by its position,
never its text.

In Firefox the extension declares this as the browsing activity data
collection Firefox names (`data_collection_permissions`, required:
`browsingActivity`), since open tabs' titles and URLs leave the browser for
another program on the computer, even though they never leave the computer.
Firefox shows the declaration and asks for consent when the extension is
installed; that built-in consent needs Firefox 140 or later.

`register` writes a small manifest for each browser that names the host's
path and the extension ids allowed to start it; it holds no browsing data.
The repository's PRIVACY.md has the rest.
