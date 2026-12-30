# Privacy: browser-bridge

The extension reads each normal window's tabs: title, and the URL
for web addresses, `about:` pages and views of a web page (DB7), with
what is needed to focus the tab again. A user name or password in a URL is
never sent, nor is anything from its first `?` or `#` on, which may be a
search or a sign in token; this is fixed in the extension and is no setting.
The path is sent, with any token a site puts in it, and so is the title,
which may name what was searched for. A title a page writes itself is sent
as it is, whatever it holds. A browser gives a page with no title an address
as one. A title that reads as an address, starting with a scheme or a host,
is cut before its first `?` or `#` and loses a user name and password, as a
URL does, and is sent as "New tab" when it is an excluded page's address. How
each browser writes such titles was not tried in the browsers, so one written
in another way is sent as it is. A page's own title that reads as one, such
as `java.util.List#add`, is cut too. When a tab moves on from an excluded page,
its title is sent as "New tab" until it has another or the next page has
loaded.

On its options page the extension can be told to send less: only the site of
each address, or no address at all. A title that reads as an address is then
cut to its site, or sent as "New tab". A page's own title is sent whichever is
chosen, and often names the site or the subject; leaving a host out is the
only way to send nothing of it. README.md says how such titles are told apart
and where that fails.

The extension never reads
a page's contents, and leaves out every private window unless both
its own options and the configuration file enable them, and every tab on a
host that either excludes (README.md); it reports nothing until it has both
settings. It sends this only to the native host, which sends it
only to the daemon; neither keeps anything of it, and the host's log holds event
names and categories only, naming a refused host rule by its position,
never its text.

The extension keeps the hosts and the choices set on its options page in its
browser's own storage, on this computer, and sends them to nothing: not to
the native host, and not to the log. They may say which bank its user has.
Of the browsing itself it stores nothing. The options page also shows the
hosts the configuration file names, and stores them only if they are copied.

In Firefox the extension declares this as the browsing activity data
collection Firefox names (`data_collection_permissions`, required:
`browsingActivity`), since open tabs' titles and URLs leave the browser for
another program on the computer, even though they never leave the computer.
Firefox shows the declaration and asks for consent when the extension is
installed; that built-in consent needs Firefox 140 or later.

`register` writes a small manifest for each browser that names the host's
path and the extension ids allowed to start it; it holds no browsing data.
The repository's PRIVACY.md has the rest.
