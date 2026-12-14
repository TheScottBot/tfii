# Privacy: tfiid

The daemon holds the registry: the titles, application names, URLs and
identifiers providers publish. It keeps them in memory only, for as long as
the Thing is open and its provider's session lasts, and never writes them to
disk or logs them. Recency, when switched on, is the last focus time seen in
this daemon's lifetime, held in memory only (WR8). Its log lines hold event
names, counts and reason categories (section 21). A test checks that a whole
session leaves no Thing data in any file under the user's folders.

What is indexed, and what tfii does not protect against, are in the
repository's PRIVACY.md.
