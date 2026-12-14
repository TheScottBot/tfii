# Privacy: browser-bridge

The extension reads each normal window's tabs: title, and the URL for web
pages only (DB7), with what is needed to focus the tab again. It never reads
a page's contents, and leaves out every private window. Configuration may
exclude URL hosts. It sends this only to the native host, which sends it
only to the daemon; neither keeps anything, and the host's log holds event
names and categories only.

`register` writes a small manifest for each browser that names the host's
path and the extension ids allowed to start it; it holds no browsing data.
The repository's PRIVACY.md has the rest.
