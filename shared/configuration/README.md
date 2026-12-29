# The tfii configuration file

The one configuration file of specification section 15. It is JSON, as the
theme files are, so Rust, Swift and TypeScript each read it with their
standard JSON reader and no new parser.

- `tfii-configuration.schema.json` is the one definition of every name and
  bound.
- `examples/accepted` and `examples/refused` hold sample files the reader
  and the schema must judge alike; `examples/host-rules.json` holds host
  rules each must accept or refuse, and, in `accepted_but_unreadable`, rules
  both accept that the browser still cannot read (see below).
- `shared/rust/tfii-configuration` is the reader: the file's place for the
  current user, reading, checking, and the reason for a refusal.

## Where it is

| Platform | Path |
|---|---|
| macOS | `~/Library/Application Support/tfii/configuration.json` |
| Windows | `%APPDATA%\tfii\configuration.json` (the roaming application data folder) |

A missing file is no error: every setting takes its default. The file is
written by its user; tfii never writes it. Beside it, tfii keeps
`configuration.last-good.json`, a copy of the last file it accepted (see
"What an invalid file does").

## Keys

Format version 1:

```json
{
  "format_version": 1,
  "browser": {
    "index_private_windows": false,
    "excluded_url_hosts": ["bank.example"]
  }
}
```

| Key | Required | Value | Default |
|---|---|---|---|
| `format_version` | yes | `1` | |
| `browser` | no | An object holding the two keys below | every key's default |
| `browser.index_private_windows` | no | `true` or `false`: whether private and incognito windows and their tabs may be indexed; the browser extension's own option must be on as well (section 10) | `false` |
| `browser.excluded_url_hosts` | no | A list of at most 256 host rules: tabs on these hosts are never indexed, nor are those on the hosts the browser extension's own options name (section 10) | `[]` |

The browser extension holds these same two settings of its own, set on its
options page and kept in its browser (`products/browser-bridge/README.md`).
The file can only leave out more: it cannot bring back a host the extension
leaves out, and alone it does not turn private windows on.

A host rule matches its own host and every subdomain, whatever the case, and
may be written in Unicode or punycode: `bank.example` excludes
`https://online.bank.example/`, and `bänk.example` excludes the same tabs as
its punycode form. A rule is a host name: labels joined by single dots,
none empty, so no leading or trailing dot. A label holds ASCII letters,
digits, hyphens and underscores, and any character outside ASCII except
spaces, controls, invisible characters, and the compatibility forms a URL
parser maps to punctuation or a dot, such as the fullwidth solidus (the
schema's `$defs/host_rule/pattern` lists them). No label starts with a
combining mark. The last label is not a number, decimal digits or `0x` and
hexadecimal digits, since a URL parser reads such a host as an IP address:
`192.168.1.1` and `bank.123` are refused, and addresses cannot be excluded.
A rule is at most 253 characters, counted as Unicode scalars. A scheme, a
port, a path, a wildcard or any other punctuation is refused, never trimmed.

The format has no Unicode tables, so a few rules it accepts are still not a
host name a browser reads: one holding an unassigned character, or mixing
right to left and left to right letters against the bidirectional rule. The
browser bridge keeps every other rule, such a rule matches nothing, and the
bridge reports itself degraded naming the rule's position. It names in the
same way a rule the browser reads as a host no site is likely to have, such
as one with a superscript plus, read as `+`; that rule still matches the host
the browser reads.

Section 15 lists more settings: the summon trigger, enabled providers, alias
rules, recency, the panel theme, and exclusions by application or kind. They
will be added as new keys of format version 1 as each is built, so an
existing file stays valid. A tfii older than a key refuses a file that holds
it, as it refuses any key it does not know.

## File rules

The reader applies these in this order and refuses the file at the first
one broken:

1. Place. Only a regular file is read, following links. It is opened
   without waiting, and the opened file, not the path, is checked, so a
   folder, a device or a named pipe in its place, or a file that cannot be
   read, is refused as unreadable and never waited on. A link to nothing is
   a missing file.
2. Size. A file larger than the schema's `x-tfii-max-file-bytes`, 65536
   bytes, is refused. At most one byte past the bound is read.
3. Encoding. The file is UTF-8 with no byte order mark. A byte order mark of
   any kind, UTF-16, UTF-32 and bytes that are not UTF-8 are refused.
4. JSON. The file is one JSON value. A name appearing twice in one object
   is refused, since JSON readers disagree on which copy wins.
5. Version. The file is an object, and `format_version` is read before any
   other key: a file whose version is not `1` is refused as an unsupported
   version whatever else it holds. `1` may be written `1.0`.
6. Names. Every object is closed: a name the format does not have is
   refused, at every level.
7. Values. Each value has its type and bound, as the table says.

Nothing is repaired: a value out of its rule refuses the whole file. The
file is a trust boundary (section 22).

## What an invalid file does

An invalid file leaves the last good configuration in force. Each file
accepted is copied whole to `configuration.last-good.json` in the same
folder: written under a temporary name there, readable and writable by its
user alone on macOS, then renamed, so the copy is never half written. A
reader that starts with an invalid file applies that copy if it is itself
good, and still reports the problem. With no good copy either, it has no
good settings: the browser bridge then keeps whatever good settings it
already holds and, with none, reports no window or tab until the file is
mended, since the file may exclude a site it cannot read. A missing file means the defaults, and the copy
is removed, so deleting the file is how to return to them.

The reason is logged once for each change of the file, and shown: the
browser bridge reports itself degraded, with the reason as its status
detail, so `tfii providers` shows it, until a good file is written.

A reason names the field and the rule broken, and a host rule by its
position counting from 1, never by its text, since a host rule may say which
bank the user uses. For example:

```text
browser.excluded_url_hosts: rule 3 holds a character no host name holds
```

## Who reads it

The browser bridge's native host reads the file as it starts, and again
whenever it may have changed, bounded as above, and applies it when its bytes
differ from the last read, whatever the edit kept of its length and times. On
Windows it looks once a second. On macOS the system tells it of a change, and
the edit is read within about a second. Some changes are never told, and are
found by a look every 30 seconds: a folder above the file's own replaced, or
a link among those folders pointed elsewhere; permission taken from the
file's folder, or given back on a file or folder the user could not read; a
file made in a linked folder the user may enter but not list; and a change
made by another computer to a shared disk.

A file found gone after it was there is taken as gone only when it is still
gone a second later, so an editor that saves by renaming does not drop the
rules for a moment. The host sends the browser settings to the extension,
which reports no tab until it has them and its own (`products/browser-bridge/README.md`).
