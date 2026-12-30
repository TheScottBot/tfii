# The tfii transport and sessions contract

How a client or a provider reaches the tfii daemon, `tfiid`, and what the
daemon does with each connection from its first byte to its end. It is written
from what the daemon does, so that an author in Swift, C#, TypeScript, shell
or any other language can write a correct consumer or provider without
reading Rust.

The wire format, the version rules, the JSON-RPC error codes and the refusal
reasons are in [README.md](README.md), and every message and field bound is in
[tfii-protocol.schema.json](tfii-protocol.schema.json). This document does not
repeat them.

## Status of each value

The Thing and protocol contracts were frozen on 13 December 2026, at WE5
(specification, WE5 and revision 23). Every value here is marked:

- **Accepted:** the author has accepted it, and it is frozen. A change needs a
  specification revision and, where it breaks a peer, a new protocol version.
  The schema's field and list bounds and the maximum message size of 4 MiB
  were accepted on 12 December 2026; everything else in this document for
  macOS, including the socket path, every bound in the bounds table, the
  operations each role is offered, the cursor and identity rules, and the
  names of logged events and categories, was accepted on 13 December 2026.
- **Accepted (author, 15 December 2026):** the whole Windows transport
  (sections 1 and 2, Windows), proposed by WD15 in specification revision 27
  on the evidence of experiment 11 and decided as proposed in revision 28: the
  named pipe, its name's form, its security descriptor, the first instance
  rule, the client's impersonation level, the client's check of the server's
  user, the daemon's peer check, the new start failure category
  `pipe_name_taken`, the new client failure `server_user_mismatch`, and the
  Windows meanings of the existing categories `user_unknown` and
  `daemon_already_listening`. They are frozen as the macOS values are. The
  Windows transport is built (item T24, 15 December 2026) and awaits its
  first run on Windows continuous integration (section 1).
- **Accepted (author, 15 December 2026):** the Windows
  bounds the transport needed that WD15 did not give, each marked where it
  appears in section 1: how long a daemon reaching the holder of its name
  waits out a busy pipe and an unanswered hello, how often it tries its
  first instance again when that holder is gone, and how long a consumer
  waits out a busy pipe.

One additive change to the frozen contracts was approved by the author on 15
December 2026 (specification revision 28, WD23): an optional process id for
each session in the `providers.list` result, so that a consumer on Windows
can lend the foreground to the window provider's process alone. Item T23
built it as protocol version 0.2: the field `process_id` in the schema, the
generated Rust, Swift and TypeScript, the daemon, the command line, and the
lending decision in `shared/rust/tfii-foreground-lending` for the Windows
panel to use. The daemon fills the field from the process id its transport
reads, which only the Windows pipe does, so it waits for the pipe (item
T24) to read one.

A second additive change, this time to the frozen Thing, was approved by the
author on 19 December 2026 (specification revision 29): an optional
`position` in a Thing's details, the schema's `Position`, an integer from 0
to 9,007,199,254,740,991, giving the Thing's place among the Things with the
same parent from the same provider session, lower first, with gaps allowed.
Item T30 built it as protocol version 0.3. The browser bridge sends each
tab's index in its window, and the daemon names a positioned Thing's nearest
siblings in its search context line (specification section 7). The daemon
sends a Thing's position only to a consumer that negotiated minor version 3
or later, and a provider sends one only once its hello was answered at minor
version 3 or later.

Where a behaviour is specified and not yet built, it says so and names the
item that builds it.

## 1. Where the socket lives

### macOS

The daemon listens on a Unix domain stream socket.

| Value | Content | Status |
|---|---|---|
| Socket directory | `$HOME/Library/Application Support/tfii/socket` | Accepted |
| Socket file | `tfiid.sock` in that directory | Accepted |
| Lock file | `tfiid.lock` in that directory | Accepted |
| Name the socket is made under | `tfiid.new` in that directory | Accepted (revision 35) |
| Longest socket path | 103 bytes | Accepted |
| Directory mode | 0700 | Accepted |
| Socket mode | 0600 | Accepted |

How a client finds the socket:

1. Read the environment variable `HOME`. If it is unset or empty, there is no
   socket path; do not guess one, and do not look the user up in the user
   database instead, since the daemon does not either.
2. Join `Library/Application Support/tfii/socket/tfiid.sock` to it with one
   `/` between them, or none if `HOME` already ends in `/`.
3. The joined path must be absolute and at most 103 bytes, counted as bytes
   of the whole path, not characters. macOS holds a socket path in
   `sun_path`, 104 bytes with its terminating zero, so a longer path cannot
   be bound or connected to. Refuse a longer path by name rather than passing
   it to the operating system.

`HOME` is used rather than `TMPDIR` because a client started over a remote
login, or by a browser for its native host, may not see the daemon's
`TMPDIR`, while every process of the user sees the same home. A process run
with another `HOME`, such as under `sudo`, looks for a different socket.

`tfiid` takes no arguments and has no socket path override: it is started by
its `LaunchAgent`, or by hand, and always derives its path from its own
`HOME` as above. A daemon for testing is started with `HOME` set to another
directory.

What the daemon does when it starts, in order:

1. Creates the directories above the socket directory if they are missing,
   with the default mode.
2. Creates the socket directory with mode 0700 if it is missing, and sets that
   mode exactly, whatever the umask.
3. Checks the socket directory, without following a link: it must not be a
   symbolic link, must be a directory, must belong to the daemon's user, and
   must have mode 0700 exactly. An existing directory is never loosened or
   tightened; any other state stops the daemon. Only the socket directory is
   checked, not the directories above it.
4. Takes an exclusive lock on `tfiid.lock`, created with mode 0600 if missing,
   and holds it for its lifetime. The kernel releases it when the process
   ends, however it ends. Anything at that path other than a plain file, such
   as a link or a directory, is never followed or deleted, and stops the
   daemon. If another process holds the lock, another daemon is running, and
   this one stops. So at most one daemon per socket directory listens.
5. Makes its socket under the name `tfiid.new`, listening, with mode 0600.
   Between the bind and the mode change only the user can enter the
   directory, so nobody else can reach it. A socket already at that name was
   left by a daemon stopped at this step, and is removed first.
6. Renames it to `tfiid.sock`, in one step, replacing a stale socket there.
   With the lock held no other daemon is listening, so a socket at the path
   is left from one that is gone.

At either name, anything other than a socket owned by the daemon's user is
never deleted or replaced, and stops the daemon.

So the socket's own name appears, or changes, only when a connect to it
succeeds, and that change to the directory is the sign that a daemon is ready
(section 3). A client never connects to `tfiid.new`. The kernel keeps the
name a socket was bound under, so a client that asks for its peer's address
(`getpeername`) reads the path ending in `tfiid.new`; the peer's user is read
as before.

The daemon removes neither the socket nor the lock file when it ends. A client
that finds the socket but has its connection refused is talking to a stale
socket, and the daemon is not running, or, rarely, to a daemon whose listen
queue is full (section 3).

### Windows

Built by item T24 on 15 December 2026, in `tfiid-ipc` and `tfii-client`;
its Windows tests await their first run on Windows continuous integration.
It was proposed by WD15 (specification revision 27), from experiment 11 on
the author's Windows machine, whose results the author keeps privately, and
accepted by the author as proposed on 15 December 2026 (specification
revision 28).

The daemon listens on a named pipe, local to the machine.

| Value | Content | Status |
|---|---|---|
| Pipe name | `\\.\pipe\tfii-<user SID>-<session id>`: the user's security identifier in its string form, and the Remote Desktop Services session id of the daemon's process (`ProcessIdToSessionId`) in decimal | Accepted (author, 15 December 2026) |
| Security descriptor | `O:<user SID>D:P(A;;GA;;;<user SID>)`: owned by the user, and protected, so nothing is inherited, with one entry granting the user full access | Accepted (author, 15 December 2026; WD15), but for the owner, which specification revision 42 adds |
| Remote clients | Refused, with `PIPE_REJECT_REMOTE_CLIENTS` on every instance | Accepted (author, 15 December 2026; WD15) |
| First instance | Created with `FILE_FLAG_FIRST_PIPE_INSTANCE` | Accepted (author, 15 December 2026; WD15) |
| Client impersonation level | `SECURITY_SQOS_PRESENT` with `SECURITY_IDENTIFICATION` | Accepted (author, 15 December 2026; WD15) |

The name is per user and per session, so two sessions of the same user, such
as a console session and a remote one, each have their own daemon and never
meet. Every process of the user in a session forms the same name, so no
environment variable is needed. The name holds no secret, and the pipe
namespace is machine wide, so another user can create the name first, with a
descriptor of their own. The security descriptor keeps other users out of
connections into the daemon's own pipe only; what keeps a client from talking
to another user's pipe of that name is the client's check of the server's
user (below).

What the daemon does when it starts, in order:

1. Reads its own user's security identifier from its process token, and its
   session id. If either cannot be read it stops with `user_unknown`.
2. Creates the first instance of the pipe with `FILE_FLAG_FIRST_PIPE_INSTANCE`,
   `PIPE_REJECT_REMOTE_CLIENTS` and the security descriptor above. Holding
   that instance is what the lock file is on macOS: at most one daemon per
   name listens, and Windows removes the name when the last instance closes,
   however the process ends, so nothing stale is left behind.
3. If creating the first instance fails with `ERROR_ACCESS_DENIED` (5), the
   name is already held, by another daemon or by another process of the user.
   Experiment 11 saw that error, not `ERROR_PIPE_BUSY` or
   `ERROR_ALREADY_EXISTS`, when a name was held. To say which it is, the
   daemon connects to the holder as a client, checks the holder's user as
   every client does (below), and sends a hello only to a holder of its own
   user: a daemon that answers stops it with `daemon_already_listening`;
   anything else, another user's process included, stops it with
   `pipe_name_taken`, whose detail says the name may be held by another user
   to keep tfii out. Either way it stops, and never takes the name over.
   Two bounds keep this short (accepted by the author, 15 December 2026): a holder
   whose every instance is busy is tried again for at most 1 second, the
   pause doubling from 10 to at most 100 milliseconds; and a holder that
   does not answer the hello within 6 seconds, the client library's call
   timeout, is not a daemon. A holder whose pipe is gone by the time it is
   reached, as when a daemon ends while another starts, has freed the name,
   so the daemon creates its first instance again rather than stopping, at
   most 3 times in all (accepted by the author, 15 December 2026); a name still
   held after that stops it with `pipe_name_taken`.
4. Creates each later instance, one waiting for each next client, with the
   same security descriptor and `PIPE_REJECT_REMOTE_CLIENTS`, without the
   first instance flag.

How a client connects:

1. Forms the name as above from its own token and session.
2. Opens it with `CreateFile`, passing `SECURITY_SQOS_PRESENT` with
   `SECURITY_IDENTIFICATION`, so that whatever process holds the instance it
   reaches can learn who it is but can never act as it. A process of the user
   can add an instance of a held name without the first instance flag, which
   experiment 11 confirmed, and a client may then reach that process instead
   of the daemon. That is inside WD15's boundary, the user's own processes,
   and the identification level keeps it from becoming more.
3. Before it sends anything, reads the owner of the pipe with
   `GetSecurityInfo` and compares it with its own user. An owner is set when
   the pipe is made, to an identity of the maker's own, so another user's pipe
   shows another user. The daemon names the user as owner in its descriptor,
   since Windows may otherwise give an administrator's pipe to the
   Administrators group (specification revision 42).
   Then reads the server's process id with
   `GetNamedPipeServerProcessId`, opens that process for limited query, reads
   the user's security identifier from its process token, and compares it
   with its own. The owner is checked as well since a process id can come to
   mean another process once the server has ended. If any differ, or cannot be
   read, it closes the
   connection and fails with `server_user_mismatch`, a client failure that
   says another user may hold the pipe's name. It never retries that
   connection as if the daemon were missing. In Rust, `tfii-client` reports
   it by name.
4. Treats an absent name, or every instance busy, as it treats a missing or
   refused socket on macOS: a provider waits, here with backoff (section 3). A
   consumer, which does not wait for a daemon that is not there, still waits
   out a busy pipe, which lasts only between one client's connect and the
   daemon's next instance: at most 500 milliseconds, the pause doubling from
   5 to at most 50 (accepted by the author, 15 December 2026). In Rust,
   `ConsumerClient::connect` does this.

Section 2 says how the daemon checks the client's user on Windows.

### Start failures

When the daemon cannot start it writes one JSON line to standard error and
exits with status 1. The line is
`{"event":"daemon_start_failed","category":...,"detail":...}`, where the
detail is a fixed phrase, or for an operating system error only its kind,
never its message, since those often name paths. When it starts listening it
writes `{"event":"daemon_started","protocol":{...},"configuration":...}`,
which names no path either.

| Category | Cause |
|---|---|
| `endpoint_unknown` | No socket path: `HOME` unset or empty, or the joined path over 103 bytes |
| `user_unknown` | The daemon's own user id could not be read; on Windows, its security identifier or its session id (accepted, author, 15 December 2026) |
| `runtime_unavailable` | The asynchronous runtime could not start |
| `configuration_refused` | A bound in the daemon's configuration is invalid |
| `directory_not_private` | The socket directory's mode is not 0700; the detail gives the mode |
| `directory_owned_by_another_user` | The socket directory belongs to another user |
| `directory_is_a_link` | The socket directory is a symbolic link |
| `socket_path_taken` | Something other than the user's socket is at the socket path or at `tfiid.new`, or the socket directory's path is not a directory |
| `lock_path_taken` | Something other than a plain file is at the lock file's path |
| `daemon_already_listening` | Another daemon holds the lock; on Windows, a daemon of the user holds the pipe's name and answers a hello there (accepted, author, 15 December 2026) |
| `pipe_name_taken` | Windows only: the pipe's name is held by a process that is not a daemon of the user, possibly another user's, squatting on the name to keep tfii out (accepted, author, 15 December 2026) |
| `bind_failed` | Any other operating system error while preparing or binding |

The category names are accepted.

## 2. Who may connect

The daemon accepts only peers running as its own user, and a client talks
only to a daemon running as its own. On every accepted
connection it reads the peer's effective user id from the kernel
(`getpeereid`, as captured at connection time) and compares it with its own.
The process id is never used, because it can be reused.

On Windows (section 1; WD15, accepted by the author on 15 December 2026;
built by T24) the pipe's security descriptor already admits only the user; the
daemon checks again on every accepted connection.
It reads the client's process id with `GetNamedPipeClientProcessId`, opens
that process for limited query, reads the user's security identifier from
its process token, and compares it with its own. Here the process id is used
only to reach the token while the connection is open, and a process of
another user could not have connected in its place. Experiment 11 read the
same user both this way and by impersonating the client at the
identification level, which is an equally valid second source. A peer whose
process or token cannot be read is refused as `peer_user_unknown`, and
another user's as `peer_user_mismatch`. A client of the same user running at
low integrity, or in an AppContainer, is expected to be refused by the pipe's
default integrity label, and an elevated client of the same user to connect;
WE5's Windows tests check both.

A client checks the other way before it sends anything. On Windows it does so
as section 1 says. On macOS the Rust client reads the listening process's user
with the same call, and the panel, whose networking library does not tell it,
reads the owner of the socket's file; another user's is refused as
`server_user_mismatch`. The socket's directory admits only the user, so this
matters only if that is ever loosened, as by an access control list, which the
daemon does not look for.

- Another user's peer is refused.
- A peer whose credentials cannot be read is refused, since it cannot be shown
  to be the user.
- A peer already gone before its credentials are read is counted apart.

A refused peer is sent nothing: the daemon closes the connection at once and
counts the refusal (`peer_user_mismatch`, `peer_user_unknown` or
`connection_closed_before_check`). For a consumer, same user is the boundary:
any process of the user can connect as one and read every Thing, an accepted
risk the specification states in section 22.

### Which program a provider is

On macOS a daemon signed with a certificate asks more of a provider (WD6,
specification revision 51). At its hello the peer must be the program tfii
signs for that provider id: the same signing certificate as the daemon's own,
and the identifier listed for the id.

| Provider id | Signing identifier |
|---|---|
| `macos-windows` | `io.github.thescottbot.tfii-provider-macos-windows` |
| `browser-bridge` | `io.github.thescottbot.tfii-browser-native-host` |

The daemon reads the peer's audit token (`LOCAL_PEERTOKEN`) as it accepts the
connection. A token names a process and the program it runs, so neither a
reused process id nor a process that has since become another program passes
for the one that connected. macOS then says whether that program meets the
requirement. This takes a few milliseconds, on a thread of its own, so nothing
else waits for it. An enabled provider id that is not in the table is refused.

The daemon's own signature alone decides whether it asks. Signed ad hoc or not
at all, as a development build is, it checks the user only, and its start line
says `any_of_the_user`. A daemon that cannot read its own signature does not
start (`own_signature_unreadable`). On Windows nothing more than the user is
checked yet.

A program whose file is replaced while it runs is refused, since macOS can no
longer say what it is; started again, it is accepted. The installer replaces
the native host before it stops the daemon, so a browser that starts its host
again finds the new one.

One gap is left, and it lasts only until the daemon reads the token, as it
accepts the connection. The kernel names the process that last used the other
end, as it is at that moment. A program that connects, writes its hello and has
become tfii's own signed program by then is taken for that program; one that
changes later is refused. A process that holds the daemon up before it accepts
can make that time longer.

## 3. Connection lifecycle

### Order of checks

If accepting a connection fails, for example when the process has run out of
file descriptors, the daemon counts `accept_failed`, pauses 100 milliseconds
so a lasting failure is retried at a bounded rate, and accepts again.

For each accepted connection the daemon:

1. checks the peer's user (section 2);
2. takes one of the 64 places on open connections (below);
3. waits for hello, at most the hello timeout, 5 seconds, counted from this
   point;
4. negotiates the version and the role;
5. for a provider, checks that its id is enabled and, where it is asked, which
   program it is (section 2), then the rest of section 5;
6. sends the welcome or a refusal.

A connection that has not yet said hello may take any of the 64 places. When
every place is taken, a new connection takes the place of the connection that
has waited longest for its hello; that one is closed, sent nothing, and
counted as `place_taken_before_hello`. A connection that has said hello is
never displaced, so only when all 64 places are held by connections past
their hello is a new connection closed, sent nothing, and counted as
`too_many_connections`. Consumers are limited at their hello to 64 less the
8 places held for providers (below). Together these mean that peers which
connect and never say hello cannot keep out a provider that says hello
promptly: each new connection displaces the oldest of them, and the hello
timeout ends the rest.

The last place is for the providers tfii owns, which is the window provider
(section 5): consumers and other providers together take at most 63, so
however many browsers are connected the window provider finds a place.

Under a flood of connections the kernel's listen queue may fill before the
daemon accepts, and a connect is then refused by the kernel
(`ECONNREFUSED`) without the daemon seeing it. A refused connect looks the
same as no daemon running, so a provider waits after one rather than giving
up. It does the same for a socket that does not exist yet, as when a provider
starts beside the daemon at login. A provider never retries a refused hello.

How a provider waits:

- **On macOS, for the daemon itself.** It watches the socket directory for
  changes (`kqueue`, `EVFILT_VNODE`) and connects again when it changes, since
  the socket takes its name only once the daemon is listening (section 1). It
  starts the watch before the connect that decides to wait, or a daemon ready
  in between is missed. While the directory does not exist it watches the
  nearest one above that does. Behind this stand a slow look now and then,
  for a change that was never told, such as a directory higher up being
  replaced, and for a listen queue that was full, which changes nothing in
  the directory, and a bound of the provider's own
  choosing after which it gives up. Neither is how a daemon is met.
- **On Windows, by trying again.** Nothing tells a process that a named pipe
  was created, so a missing or busy pipe is tried again with bounded
  exponential backoff, up to the same kind of bound.

A wait that ends connected, or that is stopped by a request to end, is a
normal start and is not logged. One that ends with no daemon is logged with
why it began, how it ended, its attempts and its length, and nothing is
written before it ends. In Rust,
`tfii_client::daemon_wait` does all of this.

The browser bridge's native host is a provider that the browser starts and
ends, so it waits with no bound of its own: it goes on until the browser
closes its port, which it watches for meanwhile. A wait that fails is logged
in one line that holds only the failure's category, `connect_failed` or
`server_user_mismatch`, without the attempts or the length. A wait
the browser ends is not logged as a wait.

A consumer that stays open, as the macOS panel does, waits in the same way,
with no bound, since it must meet the daemon whenever that starts. Having no
end at which to log, it logs an absence when its first slow look, after 30
seconds, still finds no daemon, once for each reason it finds. A daemon that is there but drops its
connections or refuses the hello changes nothing in the directory, so the
panel tries that one again with growing delays, which a change to the
directory cuts short, and reaches at most one daemon a second that way. A
consumer that makes one call, such as the command line client, does not wait.

### Hello first

The first message must be a `hello` request (see the README's version rules).
Until it arrives:

- A line the codec refuses is answered as the README says, and the daemon
  keeps waiting for hello within the same timeout. Notifications are never
  answered.
- Any other request is refused with `hello_required` and the connection is
  closed.
- A notification or a response is counted as `hello_required` and the
  connection is closed, with no answer, since it has no id to answer.
- An oversized line closes the connection as below.
- No hello within 5 seconds closes the connection, with no answer, counted as
  `hello_timed_out`.
- If a newer connection takes its place first, the connection is closed with
  no answer, counted as `place_taken_before_hello`, even when its hello had
  just been read.

A hello at another major version is refused with `unsupported_version` and the
connection is closed.

### The welcome

The welcome is the `hello` result. Its `protocol` is the negotiated version,
and `session` is `{"role":"consumer"}` or
`{"role":"provider","epoch":N}`.

| Field | Consumer welcome | Provider welcome |
|---|---|---|
| `operations` | `things.list`, `things.search`, `things.get`, `things.focus`, `providers.list`, `changes.subscribe` | `provider.snapshot`, `provider.changes`, `provider.status`, `goodbye` |
| `filter_fields` | The search grammar's filter fields: `kind`, `app`, `provider` | The same |
| `kinds` | Every kind declared by a live provider session, once each, the earliest session's declaration first, at most 256 | The kinds this provider declared, as it declared them |

A provider also answers the daemon's `provider.focus` requests, which are not
listed because the provider does not call them. All of these are accepted.

A consumer's hello is refused with `too_many_sessions`, and the connection
closed, when the consumer places are full: 56 of the 64 places are open to
consumers, and 8 are held so that a restarting provider always gets in
(counted as `consumer_places_full`). Providers have no bound of their own
beyond the 64 places, the one of them held for an owned provider (a hello
from any other then refused with `too_many_sessions` and counted as
`provider_places_full`), and the per provider bounds in section 5. The number
held for providers may be set to 0, which holds none back; it must be less
than the 64 places, so consumers always keep at least one.

A provider's hello is refused, and the connection closed, as section 5 sets
out.

### Requests on an open connection

The daemon reads one line at a time and handles each message before reading
the next. Answers to a connection's requests therefore come in the order the
requests were sent; a client may send several before reading, but a slow
request, such as a focus waiting on its provider, holds up those behind it,
and change events wait too. A focus can take up to the 2 second focus
timeout, so a client should wait longer than that for any answer: the Rust
client waits 6 seconds, three times the focus timeout, before giving up on a
call.

Request ids are the client's own. The daemon echoes each in its answer and
does not check that they are unique; since answers come in order, a client
that reuses an id still matches answers, but unique ids, such as a counter
from 1, keep a log readable and are recommended.

After the welcome:

- A line the codec refuses is answered as the README says, unless it was a
  notification, and **the connection stays open**. It is counted by the
  codec's category: `unparseable_line`, `invalid_request`,
  `method_not_found` or `invalid_params`.
- A second `hello` is answered with `-32600` and no reason, and the connection
  stays open (`hello_repeated`).
- A request the role may not make is refused with `role_not_permitted`, and
  the connection stays open. A notification the role may not send, such as a
  provider notification from a consumer or a `changes.event` from a provider,
  is counted as `role_not_permitted` and ignored. A response the daemon did
  not ask for is counted as `unexpected_response` and ignored, except a
  provider's `provider.focus` result for a request id it does not know or
  has stopped waiting for, which is counted as `late_focus_result`
  (section 5).
- `goodbye` from either role ends the connection. The daemon never sends a
  goodbye itself; it closes.

There is no idle timeout: a connection that sends nothing may stay open.

### What closes a connection

| Event | Answer before closing | Counted as |
|---|---|---|
| Peer of another user, or unknown | None | `peer_user_mismatch`, `peer_user_unknown`, `connection_closed_before_check` |
| Every place held by a connection past its hello | None | `too_many_connections` |
| Its place taken by a newer connection before it said hello, all places being taken | None | `place_taken_before_hello` |
| No hello within 5 s | None | `hello_timed_out` |
| A request other than hello first | Refusal, `hello_required` | `hello_required` |
| A notification or response first | None | `hello_required` |
| A refused hello: another major version, consumer places full, any provider refusal | The refusal | As the refusal |
| A line longer than the maximum message size, at any time | One error, `-32600` with the reason `oversized` and a null id, since the line was never kept to read its id | `oversized_line` |
| A line begun after hello and not finished within 10 s | None | `line_never_finished` |
| A provider still replacing its Things after 2 s (section 5, Snapshots) | None | `replacement_never_finished` |
| A line the daemon cannot write within 5 s | None | `write_timed_out` |
| A lagging subscriber whose fresh snapshot cannot be made | None | As the snapshot's failure |
| `goodbye`, or the peer closing | None | Nothing, or for a provider the session's end (section 5) |

An oversized line closes the connection because the stream is no longer at a
line boundary. The line completion deadline stops a peer that trickles bytes
to hold a place; it applies once hello is accepted, and before then the hello
timeout covers the same case. A trailing fragment with no line feed when the
peer closes is not a message and is dropped.

### The client's write timeout

The Rust client in `tfii-client` also waits at most 5 seconds to write one
line, the same value as the daemon's write timeout. A daemon that takes no
line for that long ends the connection on the client's side; the timeout is
counted, waiting calls and readers see the end, and every later write fails at
once. A client in another language should do the same, so that a daemon that
stops reading never holds its writer for ever.

## 4. Consumer operations

Results that carry a list are cut by two bounds: the schema's count bound for
the list, and a byte budget of the maximum message size less 4,096 bytes kept
for the envelope (4,190,208 bytes). A page or result list takes the leading
items that fit both.

### `things.list`

Things in a stable order, ascending by Thing id compared as bytes, a page at a
time.

- `limit` is at most 1,000 by the schema, and a page may hold fewer when the
  byte budget is reached first.
- When more Things follow, the result carries `next_cursor`; pass it back
  unchanged as `cursor` for the next page. Its absence means the listing is
  complete.
- A cursor is opaque, and a client must not build or parse one. Today it is
  the daemon's generation and the offset of the next page,
  `generation.offset`. The generation starts at 0 each time the daemon starts
  and moves on with every change to the Things, so a cursor from an earlier
  run can match by chance and must not be kept across a daemon restart.
- The daemon splits a cursor at its first `.`. It accepts the cursor when
  both parts are non-empty and made only of the ASCII digits `0` to `9`, the
  first part's value equals the current generation, and the second part's
  value is less than the number of Things now held; that value is the offset
  of the page. Leading zeros are accepted; a sign, any other character and
  any other kind of digit are refused. Any other cursor, including one given
  before the Things last changed and one at or past the end, is refused with
  `-32602` and no reason, counted as `invalid_cursor`. List again from the
  start.

So a listing is consistent: a client either reads every page of one state or
is told to start again.

### `things.search`

Ranked results with their context lines, from the in memory index, never by
asking providers. `limit` is at most 200. A query the grammar refuses is
refused with `invalid_query`, its message explaining why. That message is
the only place the daemon sends a peer's own text back, and only to the same
peer: for an unknown filter field it names the field as the peer wrote it,
when the field is at most 32 characters, and otherwise gives only its
length. Other query refusals give a position or a fixed sentence. If the
index cannot be built the request is refused with `internal_error`
(`search_index_refused`).

### `things.get`

The live Thing with this id, or a refusal with `not_found`
(`thing_not_found`). An id from a session that has ended is not found.

### `things.focus`

The daemon routes the focus to the provider session that owns the Thing and
answers with its outcome, exactly as the provider reported it. The answer is
always a success result carrying an `outcome`:

| Case | Outcome |
|---|---|
| No live Thing has the id, including any id from an ended session | `not_found`, without asking any provider |
| The owning session said `can_focus: false` in its hello | `failed`, `other`, detail `this provider cannot focus` |
| The session already has 16 focus requests outstanding | `failed`, `provider_unavailable`, counted as `focus_queue_full` |
| The provider does not answer within 2 seconds | `failed`, `timed_out` |
| The provider's session ends before it answers | `failed`, `provider_unavailable` |
| The provider answers with a JSON-RPC error | `failed`, `other`, detail `the provider answered with an error`; the provider's own text is not passed on |
| The provider answers | Its outcome, unchanged |

A result that arrives after the 2 second timeout is dropped and counted as
`late_focus_result`. Each outcome is counted by result and reason. A focused
Thing is remembered in memory for recency ranking when that is turned on.

### `providers.list`

Every provider enabled in the daemon's configuration, in provider id order,
each with its live sessions in the order they began, each session with its
instance label and its status. A provider with no live session is listed with
`sessions: []`, under the display name its last session gave, or under its
provider id if it has not connected since the daemon started. At most 64
providers are enabled and at most 16 sessions listed for one provider, which
the configuration checks when the daemon starts; were the listing ever too
long, it would be refused with `internal_error` (`snapshot_too_large`).

Each session may also carry `process_id`, the schema's `ProcessId`, an
integer from 0 to 4,294,967,295, added in protocol version 0.2 (item T23,
specification revision 28, WD23). On Windows the daemon reads it from the
pipe with `GetNamedPipeClientProcessId` when the session connects (the pipe
is built by item T24) and leaves it out if that read fails; on macOS the
daemon reads no process id (section 2) and leaves the field out. It is sent
only to a consumer that negotiated minor version 2 or later, since a peer
never sends anything newer than the negotiated version. A consumer in front
lends the foreground with `AllowSetForegroundWindow` to the process of the
live session of the Thing's own provider, and to no other, just before it
sends `things.focus`: only when that provider has exactly one live session
carrying a process id, never to 4,294,967,295 (`ASFW_ANY`, every process)
nor to 0, and it sends `things.focus` whether or not it lent.

### `changes.subscribe`

A subscription carries the registry's change feed.

1. The daemon answers the request with `{"method":"changes.subscribe"}`.
2. It then sends the whole registry as `changes.event` notifications whose
   change is `snapshot`: parts numbered from 0, each within 1,000 Things and
   the byte budget, the last marked `last: true`. An empty registry is one
   empty part marked last. Every part carries the same `sequence`: that of the
   last change the snapshot reflects, or 0 before any change.
3. After the last part come `added`, `changed` and `removed` changes, each
   with the next `sequence`, rising by one.

The snapshot is taken and the subscription registered at one instant, so no
change is missed and none is sent twice. If the snapshot cannot be made, the
request is refused with `internal_error` instead, counted as
`snapshot_too_large` (more Things than the snapshot's parts can number) or
`thing_past_message_budget` (one Thing too large for any message, which the
schema's bounds rule out).

The changes are each provider report's net effect, not a replay of what the
provider sent. When a report is applied, every Thing it touched is compared
with how it stood before, and each is published at most once, in its final
state. Every Thing still present comes first, ordered by its depth in the
tree as it now stands, shallowest first, so a parent comes before its
children; then every removal, ordered by depth in the tree as it stood
before, deepest first. Only between Things of the same depth does the order
follow the order the report first touched them. So:

- the provider's snapshot in section 8 reports a window and its tab, and the
  feed carries two `added` changes, the window first, then the tab;
- a report that adds a Thing and removes it again, or a snapshot that sends
  a Thing again unchanged, publishes nothing for it.

There is never a replay. When a subscriber falls behind, so that more than
1,024 events or more than 4 MiB of encoded events wait for it, everything
queued for it is dropped and it is sent a fresh snapshot, from part 0, in
place of what it missed (counted as `subscriber_resnapshot`). There is no
other marker. **A client must treat every `snapshot` part 0 as the start of a
new picture**: discard what it holds and rebuild from the parts. The sequence
numbers jump across the gap. A subscriber that disconnects and returns
subscribes again and gets a fresh snapshot; one that subscribes again on the
same connection replaces its subscription the same way. One subscription per
connection.

If the fresh snapshot cannot be made, the connection is closed rather than
leave a feed with a gap, and counted as above.

### A filtered subscription

A subscription may carry a filter query in the search grammar, as
`{"query": "..."}` in its parameters (specification revision 22, section 6).
Without one, or with empty parameters, the feed carries every Thing as above.
A client never parses the query; the daemon parses it once, when the
subscription is made.

- An invalid query is refused exactly as `things.search` refuses it: `-32000`
  with the reason `invalid_query` and the same message, counted as
  `invalid_query`. Nothing follows the refusal.
- A refused subscription, for any reason, ends any earlier subscription on
  the connection, so a client never takes the earlier one's changes for the
  refused one's.
- The query matches exactly the Things a search for it would return were its
  limit past every Thing: its terms across title, aliases, searchable
  metadata, application name and parents' titles, and its filters. A generic
  window collapsed into a richer one is never a match, as it is never a
  result.
- The snapshot holds only the matching Things, in parts as above, every
  part carrying the subscription's own number, 0 for a new subscription (see
  the numbering below). A matching Thing's parent is sent only if it matches
  too.
- After each provider report, every Thing that matches or that the
  subscriber holds is compared, not only the Things the report touched, since
  a Thing matches through its parents' titles: a Thing that starts matching
  arrives as `added`, one that stops matching or is removed arrives as
  `removed`, and one that still matches arrives as `changed` when the report
  changed it. Nothing is sent for a Thing that neither matches nor was held.
- Order, as in the unfiltered feed: every `added` and `changed` first,
  ordered by depth in the tree as it now stands, shallowest first, so a
  parent comes before its child; then every `removed`, ordered by depth in
  the tree as it stood before, deepest first. Both hold across the Things the
  report touched and those it did not, and across Things that stop matching
  and Things the report removed. Between Things of one depth the order is the
  order the report touched them, then, for Things it did not touch, the order
  of their ids. A removed Thing's earlier depth is read from the parents the
  subscriber was last sent, where the registry no longer holds them.
- A filtered subscription numbers its own events, not the registry's: its
  snapshot's parts carry 0, and each change it is sent carries the next
  number, rising by one per change actually sent, as the schema's `Sequence`
  states. Changes the filter leaves out take no number. A filtered feed's
  numbers say nothing about the registry's, and a filtered and an unfiltered
  subscription number the same change differently. Subscribing again,
  filtered or not, starts afresh: a filtered snapshot again carries 0.
- Falling behind is as above, the fresh snapshot filtered by the same query,
  except that its parts carry the number of the last change sent, so a
  filtered feed's numbers never jump or fall across the gap, and the next
  change carries the number after it. A filtered subscription that has sent
  as many changes as `Sequence` holds is ended by closing the connection,
  counted as `snapshot_too_large`.
  If the search index cannot be built, so that nothing a query matches can be
  known, the subscriber is sent a fresh snapshot; if that cannot be made
  either, the connection is closed, counted as `search_index_refused`.

Each filtered subscriber costs the daemon one match of its query over every
Thing for each provider report that changes anything, about the cost of one
search, and holds one Thing id for each Thing it holds. So at most 8 are open
at once; the next is refused with `too_many_sessions`, counted as
`filtered_subscriptions_full`, and the connection stays. Subscribers without a
query cost no search, and those sent a snapshot of the same state share one
copy of it.

## 5. Provider lifecycle

A provider is a separate process with its own connection. Every provider,
built in or external, speaks the same protocol.

### Hello and the welcome

A provider's hello names its `provider_id`, a `display_name`, an
`instance_label` for this session (display only, untrusted), its `kinds`, each
with a continuity of `session` or `durable`, and `can_focus`.

The daemon refuses the hello, answers once and closes the connection when:

| Cause | Answer | Counted as |
|---|---|---|
| The provider id is not enabled in configuration | Refusal, `provider_not_enabled` | `provider_not_enabled` |
| The peer is not the program tfii signs for that id (section 2) | Refusal, `role_not_permitted` | `provider_program_unrecognised` |
| The peer's file was replaced or removed after it started (section 2) | Refusal, `role_not_permitted` | `provider_program_replaced` |
| The peer ended before it could be checked (section 2) | Refusal, `role_not_permitted`, which nothing reads | `connection_closed_before_check` |
| The provider is owned by tfii as a single instance and a session of it is live | Refusal, `too_many_sessions` | `single_instance_already_live` |
| The provider id already holds 8 live sessions | Refusal, `too_many_sessions` | `too_many_sessions_for_provider` |
| The hello declares a kind more than once | `-32602`, no refusal reason | `kind_declared_twice` |
| The daemon has used every epoch the protocol can express | Refusal, `internal_error` | `epochs_exhausted` |

Whether a provider is owned by tfii comes only from a table built into the
daemon, never from its hello. Today the daemon enables `browser-bridge` and its
own platform's window provider, `macos-windows` or `win32-windows`, which it
owns as a single instance; the configuration file that will set this is not built
(specification section 15). These ids are accepted.

Otherwise the session opens with a new epoch, unique among every session the
daemon has accepted since it started, across all provider ids, and the
welcome carries it. Its status starts as healthy. Epochs do not start at 1:
each run starts from its own random base (see Reconnecting and continuity).

### What a provider sends

| Message | Content | Rules |
|---|---|---|
| `provider.snapshot` | One part of a full snapshot | Parts numbered from 0, each next in order, the final one `last: true`. Send one after the welcome, and again at any time |
| `provider.changes` | `added`, `changed`, `removed` | In order, after the Things they name were reported |
| `provider.status` | `healthy`, or `degraded` with a reason category | Send on every change; report failures here, never by going quiet |
| Result of `provider.focus` | `focused`, `not_found`, or `failed` with a reason | Within 2 seconds of the request |
| `goodbye` | Nothing | The last message; then close |

Each line is at most 4 MiB, so a large snapshot or batch of changes is split
into several messages, each within 1,000 items and the byte budget of
section 4.

These are all notifications except the focus result, so **the daemon never
answers them, even when it refuses part or all of one, and even when the line
is not a valid message at all**. What it refuses shows only in the daemon's
counters and its log; the provider is never told.

A provider in any language can check itself three ways:

- **The daemon's log.** `tfiid` takes no arguments; it is started by its
  `LaunchAgent`, or by hand from a shell, and writes its log to standard
  error. A refusal of a whole line or hello appears as `refused` with its
  category, and refusals inside a report appear as `report_partly_refused`
  with the provider id and a count (section 7). The log never names the
  Thing, so compare the count with what was sent.
- **`providers.list`.** A consumer connection shows whether the session is
  live, with its instance label and the status the provider last reported,
  and `things.list` or a subscription shows which Things the daemon holds.
- **The contract suite.** `tfii-provider-contract` runs a provider against a
  double of the daemon and judges the 13 checks below. It is a Rust library:
  a provider in another language is run from a small Rust test that
  implements `ProviderUnderTest`, whose `start` is handed a `DaemonEndpoint`
  and starts the provider, for example as a child process, told the
  endpoint's socket path by an argument or environment variable of the
  provider's own choosing. The test passes a scratch directory to
  `run_provider_contract_suite`, and the suite binds one double at
  `<scratch>/welcomed/double.sock` and another at
  `<scratch>/refused/double.sock`. The longer of these adds 21 bytes to the
  scratch directory's path, so under the 103 byte limit that path may be at
  most 82 bytes.

The daemon itself has no socket path override: it always listens at the path
derived from its own `HOME`. To run a second daemon for testing, start it
with `HOME` set to another directory whose joined path fits 103 bytes, and
point the provider at that socket.

### Snapshots

- Part 0 starts a new snapshot and abandons any snapshot in progress.
- Every other part must be the next in order. A part out of order, repeated,
  or after a missing part is refused, nothing in it is applied, and the
  snapshot in progress is abandoned, so later parts are refused too until a
  fresh part 0 (registry counter `SnapshotPartOutOfOrder`).
- The Things of each accepted part are added or changed at once.
- Only the part marked last removes anything: every Thing of the session that
  no part of this snapshot and no change during it reported.
- Abandoning a snapshot removes nothing itself. While one is in progress the
  Things it replaces are still held, so what a session and all sessions truly
  hold is bounded at twice each bound of section 6, and a Thing past that is
  refused as one past the bound is. So a session near its byte budget that
  breaks a snapshot off, then sends another with new local ids, can have all
  of that one refused and end holding nothing: it sends its snapshot again.
- A session may hold both sets for 2 seconds at most. The time runs from a part
  0 sent over Things the session already holds until a snapshot completes;
  starting again or breaking off does not stop it. Past it the daemon closes
  the connection, and the session ends with every Thing it held. The 2 seconds
  are shared by every session of the provider id, those that come later too.
  Time spent, by each session that replaces, is kept, and wears off at a tenth
  of the time in which none of them does, so reconnecting, taking turns, or
  finishing just in time and starting again leaves only what was left. A
  snapshot begun while the session holds nothing replaces nothing and is not
  timed, so a slow provider that is ended here gets through when it reconnects,
  and at once. A session can so be ended for time its provider's other sessions
  spent: send the parts of a snapshot straight after one another, and later
  news as changes, not as a new snapshot. Time spent has no ceiling, so eight
  sessions that replace at once for 2 seconds rest 160 for the whole window.
- A Thing the registry then refuses, for its kind or its durable id, counts
  until the report it came in is settled, and in place of any version already
  held, so one report can take a byte bound past itself, by no more than the
  report's size and that of one largest Thing.

### What the daemon refuses or tolerates in a report

| A provider reports | The daemon | Counted as |
|---|---|---|
| A Thing whose kind its hello did not declare | Refuses the Thing | Registry counter `UndeclaredKind` |
| `changed` for a local id the session does not hold | Refuses the change | `changed_thing_never_reported` |
| `removed` for a local id the session does not hold | Refuses the removal | Registry counter `UnknownLocalIdRemoved` |
| `added` for a local id the session already holds | Treats it as a change to that Thing | Not counted |
| The same local id twice in one snapshot, or again in a later report | Keeps the last version; a local id names one Thing in its session | Not counted |
| A durable local id already held by another live session of the same provider id | Refuses it; the first session keeps it | Registry counter `DurableIdHeldByAnotherSession` |
| A local id whose kind's continuity differs from the Thing it named before | Replaces the old Thing, which gets a new id | Not counted |
| A parent that is not a live Thing of the session | Keeps the Thing without a parent, and links it if that parent is reported later | Not counted |
| A parent that would make a cycle | Keeps the Thing without a parent | Registry counter `ParentWouldFormCycle` |
| A Thing whose composed id would pass 512 characters | Refuses the Thing | Registry counter `ThingIdTooLong` |
| A Thing past the session's 5,000 | Refuses the Thing | Registry counter `TooManyThingsInSession` |
| A Thing past 16 MiB of Things for the session | Refuses the Thing | `session_byte_budget_reached` |
| A Thing past 7,500 Things across all sessions | Refuses the Thing | `total_thing_bound_reached` |
| A Thing past 64 MiB of Things across all sessions | Refuses the Thing | `total_thing_bytes_reached` |

A Thing's bytes are its size encoded as compact JSON, as the daemon re-encodes
it. A change to a Thing already held counts only the difference. While a
snapshot is in progress, the bounds apply to the set the snapshot will leave,
so a full session can replace every Thing it holds; a session never holds more
than twice its count bound, and to stay within that the registry may remove an
unreported Thing early (registry counter `EvictedAtBound`). Registry counters
are kept in memory and logged only as a total per report
(`report_partly_refused`, section 7). That total counts every registry refusal
in the report, including each Thing removed early under `EvictedAtBound` and a
snapshot part refused for arriving out of order.

The contract suite asks more of a provider than the daemon enforces: unique
local ids in a snapshot, no `added` for a live id, and only live parents are
breaches there, though the daemon tolerates them.

### Focus requests

The daemon sends `provider.focus` as a request with `local_id`. Its request
ids start at 1 for each session and rise by one. Answer with a success result
whose `method` is `provider.focus` and whose `outcome` is the provider's own,
with the same id. A success result for an id the daemon does not know, or one
it has stopped waiting for after the focus timeout, is dropped and counted as
`late_focus_result`; an error response for such an id is counted as
`unexpected_response`. For a durable kind, confirm the Thing's identity before
acting (specification section 4). At most 16 requests are outstanding at once
per session; past that the consumer is told `provider_unavailable` without the
provider being asked. A request the consumer has stopped waiting for no longer
counts.

### The end of a session

A session ends when the provider sends `goodbye` or its connection ends for
any reason. The registry then removes every Thing of that session at once,
and only that session's, and subscribers see each as `removed`. Nothing waits
for a reconnect.

| How it ended | Counted as |
|---|---|
| `goodbye` | Ended by goodbye |
| No goodbye, a provider tfii owns | An unexpected end; its next session of the same provider id is counted as a restart. On macOS the daemon starts nothing itself: the provider's own `LaunchAgent` restarts it (WD2). On Windows the daemon starts the window provider again after its backoff, from 1 second doubling to at most 60 seconds (WD19, specification revision 28); its supervisor is not built yet |
| No goodbye, a provider whose lifecycle belongs to another application, such as the browser bridge's native host | Ended by its owning application, never a failure and never restarted |

### Reconnecting and continuity

A provider that reconnects is a new session, with a new epoch and a fresh
snapshot. Thing ids are opaque to consumers, but the daemon composes them so
that continuity works this way:

- A kind with `session` continuity gets ids that include the epoch. After the
  session ends, its ids are stale: `things.get` and `things.focus` answer not
  found, and the new session's Things have new ids.
- A kind with `durable` continuity gets ids without the epoch. When a new
  session reports the same local id, the Thing has the same id as before.
  While a session holds it, another live session of the same provider id
  cannot.

An id with session continuity is meaningful only within one run of the
daemon. Each run draws a random base below 2^52 from the operating system's
random generator, and every epoch it issues lies above that base, rising by
one per session. So an id kept from an earlier run does not resolve to a
Thing of another session; it is not found. Two runs could overlap only if one
run's base fell among the epochs the other had issued, a chance of the
epochs issued over 2^52. A consumer that keeps ids over time, such as a macro
pad, keeps durable ids.

### The contract suite

`tfii-provider-contract` runs a provider against a double of the daemon in
two scenarios, one welcoming its hello and one refusing it, and judges 13
checks. A provider is expected to pass all of them; the two focus checks do
not apply to a provider that cannot focus or reports nothing.

| Check | What the provider must do |
|---|---|
| Hello first | Its first message is a provider hello at the daemon's major version |
| Kinds declared once | Its hello declares each kind once |
| Snapshot in order | After the welcome, it sends a complete snapshot within 5 seconds: parts from 0 in order, ending with one marked last |
| Things of declared kinds | Every Thing it reports has a kind its hello declared |
| Local ids unique in a snapshot | No local id appears twice in one snapshot |
| Removals name reported Things | A removal names a Thing that is live |
| Changes name reported Things | A change names a Thing that is live |
| Additions name new local ids | An addition names a local id that is not live |
| Parents are live Things | Every parent it names is a live Thing of its own, judged once a snapshot is whole and after each batch of changes |
| Provider messages only | It sends only provider messages, each decodable and within the size limit, one hello, and nothing after goodbye |
| Focus answered in time | A focus of a Thing it reported is answered within 2 seconds |
| Unknown focus not found | A focus of a local id it never reported is answered `not_found` |
| A refused hello ends the session | After its hello is refused it sends nothing more and closes within 2 seconds |

## 6. Bounds

Every bound the transport and sessions enforce. The schema's own bounds, the
lengths of fields and the sizes of lists, are in the schema and accepted; the
maximum message size, 4 MiB, is accepted.

| Bound | Value | At the bound | Counted as | Status | Why this value |
|---|---|---|---|---|---|
| Socket path length | 103 bytes, the whole joined path | No socket path; the daemon does not start, a client must not connect | `endpoint_unknown` at start | Accepted | macOS `sun_path` holds 104 bytes with its terminating zero |
| Open connections, either role | 64 | A new connection takes the place of the one waiting longest for its hello, which is closed unanswered; with every place past hello, the new connection is closed unanswered | `place_taken_before_hello`; `too_many_connections` | Accepted | The panel, a few command line calls and a handful of providers and browser hosts need about twenty |
| Places held for providers | 8 of the 64; 0 allowed, never all 64 | A consumer hello past the other 56 refused, `too_many_sessions`; connections not yet past hello may take any place, and are displaced as above | `consumer_places_full` | Accepted | The window provider and several browser hosts restarting at once always get in |
| Places held for owned providers | 1 of those 8; may be 0 | Another provider's hello, or a consumer's, refused, `too_many_sessions` | `provider_places_full`; `consumer_places_full` | Accepted | The window provider is the only one owned, and runs as a single instance |
| Hello timeout | 5 s from the connection's place being taken | Connection closed, unanswered | `hello_timed_out` | Accepted | A local peer that takes longer is hung, and it holds a place |
| Line completion timeout | 10 s from a line's first byte, after hello | Connection closed, unanswered | `line_never_finished` | Accepted | A local peer writes 4 MiB in milliseconds, so only a stuck or hostile peer is slower; twice the write timeout |
| Accept retry pause | 100 ms | The daemon waits before accepting again after a failed accept | `accept_failed` | Accepted | A lasting failure, such as no file descriptors, is retried at a bounded rate, not in a tight loop |
| Daemon write timeout | 5 s per line | Connection closed | `write_timed_out` | Accepted | A peer that takes no line for that long is stuck |
| Client write timeout | 5 s per line | The client ends the connection | The client's own count | Accepted | The daemon's own value: a daemon that stops reading must not hold a client for ever |
| Rust client call timeout | 6 s | The Rust client gives up waiting for an answer | The client's own | Accepted | Three times the focus timeout, since a focus is answered only after its provider, and requests are answered in order |
| Focus timeout | 2 s | The consumer is answered `failed`, `timed_out`; a later result is dropped | `late_focus_result` for the late result | Accepted | Raising a window across Spaces takes well under a second; past two the user has concluded nothing happened |
| Outstanding focus requests per provider session | 16 | The consumer is answered `failed`, `provider_unavailable` | `focus_queue_full` | Accepted | Nobody presses Return sixteen times faster than a provider answers |
| Sessions per provider id | 8 | The next hello refused, `too_many_sessions` | `too_many_sessions_for_provider` | Accepted | Three browsers with two profiles each is six; 16 is the most a listing reports |
| Things per session | 5,000 | The Thing refused | Registry counter `TooManyThingsInSession` | Accepted | The search target is 5,000 Things in all; a browser with a few thousand tabs fits |
| Thing bytes per session | 16 MiB | The Thing refused | `session_byte_budget_reached` | Accepted | 5,000 Things of about 3 KiB each |
| Things across all sessions | 7,500 | The Thing refused | `total_thing_bound_reached` | Accepted | Half again the search target of 5,000, room for several browsers |
| Thing bytes across all sessions | 64 MiB | The Thing refused | `total_thing_bytes_reached` | Accepted | 7,500 Things of about 3 KiB is 22 MiB; four sessions at their budget fill it |
| Things held for owned providers | 500 Things and 4 MiB of the two totals; may be 0 | Another provider's Thing past the rest refused | As the total it passes | Accepted | A few hundred windows; within this an owned provider's Thing is never refused for what others hold, even with the totals passed |
| Things truly held | Twice each of the four bounds above on Things, and for the totals twice the reserve besides | The Thing refused | As the bound it doubles; the registry's counter for a session's count | Accepted, with the replacement window | A set and the one replacing it |
| Replacement window | 2 s for the sessions of a provider id, together, to replace the Things they hold; time spent wears off at a tenth of the time none does | Connection closed, unanswered, and the session's Things removed | `replacement_never_finished` | Accepted, revision 50; shared by a provider id's sessions from revision 52 | A provider sends its parts straight after one another, in milliseconds; without it one session could hold twice a bound for as long as it is open |
| Subscriptions with a query | 8 | The subscription refused, `too_many_sessions` | `filtered_subscriptions_full` | Accepted | Each `tfii watch` with a filter holds one, and the panels none; each costs a search per report |
| Subscriber queue, events | 1,024 | The subscriber's queue dropped and a fresh snapshot sent | `subscriber_resnapshot` | Accepted | The same as the Rust client holds, so neither side lags first |
| Subscriber queue, bytes | 4 MiB | As above | `subscriber_resnapshot` | Accepted | One largest message, the least that always holds one event |
| Message byte budget for a list | 4 MiB less 4,096 bytes | The page, result list or snapshot part is cut, and the rest follows in the next | Not counted | Accepted | The largest envelope around a list is under a kilobyte |
| Event log queue | 4,096 events | Further events dropped from the log, never from the counters | Dropped log events | Accepted | A burst is absorbed, and a blocked standard error costs only counted log lines |
| Snapshot after the welcome, in the contract suite | 5 s | The suite records a breach | Not counted by the daemon | Accepted | Far beyond what reading a few hundred windows or tabs takes |
| Close after a refused hello, in the contract suite | 2 s | The suite records a breach | Not counted by the daemon | Accepted | A refused provider has nothing left to do |

The daemon refuses to start with a bound of zero (except the places and Things
held for providers, which may be 0), with what is held for owned providers
leaving nothing for others, with more sessions per provider than a listing
reports (16), with no place left for consumers, or with a subscriber queue
smaller than one largest message.

## 7. Observability

The daemon writes one JSON object per line to standard error, which launchd
keeps, and counts each event in memory. The log is written on its own thread
through the bounded queue above, so a standard error that blocks never stalls
the daemon; dropped lines are counted.

| Event | Fields |
|---|---|
| `connected` | `role` |
| `refused` | `category`: one of the categories named in this document, such as `peer_user_mismatch` or `accept_failed` |
| `session_started` | `provider_id`, `epoch`, `lifecycle`: `owned_single_instance`, `owned_multiple_instances` or `owned_by_another_application` |
| `session_ended` | `provider_id`, `epoch`, `reason`: `goodbye`, `unexpected_end` or `ended_by_owning_application`, and `things_removed` |
| `provider_restarted` | `provider_id` |
| `status_changed` | `provider_id`, `epoch`, `degraded`: the reason category, or null for healthy |
| `searched` | `latency_microseconds`, `results` |
| `focus_answered` | `result`: `"focused"`, `"not_found"`, or `{"failed":reason}` with the failure's reason |
| `subscriber_resnapshot` | None |
| `report_partly_refused` | `provider_id`, `refusals`: how many registry refusals the report caused, counting refused Things and changes, each Thing removed early under `EvictedAtBound`, and a snapshot part refused for arriving out of order |

Plus `daemon_started` and `daemon_start_failed` (section 1). `daemon_started`
carries `provider_programs`: `signature_checked` or `any_of_the_user`
(section 2). A consumer is
logged as connected once its welcome is sent, a provider once its session
opens. The registry keeps its own counts by category, of refusals,
associations and sessions, in memory; no protocol operation exposes the
counters.

Never logged: titles, URLs, paths, metadata values, queries, local ids, Thing
ids, client names, display names, instance labels, a degraded status's or a
focus failure's detail text, a provider's error text, an operating system
error's message, or the socket path.

A peer's own text is not echoed back in an error either: a line the codec
refuses is answered with a fixed sentence. The one exception is a refused
search query, whose message may name, to the same peer only, an unknown
filter field that peer wrote, of at most 32 characters (section 4).

## 8. A minimal worked session

A provider for Firefox's tabs and a consumer, against a daemon with
`browser-bridge` enabled. Each line below is one NDJSON line as it crosses
the socket, and each is valid against the schema; they were recorded from
the daemon (key order aside, which carries no meaning) and decoded by the
codec. Ids such as `14:browser-bridge/s1/tab-31` are shown as the daemon
composes them today; a consumer treats them as opaque. The lines were
recorded when the first epoch of a run was 1; a run now starts from a random
base, so a real session shows a larger epoch, such as
`14:browser-bridge/s3141592653589/tab-31`, and everything else is the same.

The provider says hello and is welcomed with epoch 1:

```
{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"provider","protocol":{"major":0,"minor":1},"provider_id":"browser-bridge","display_name":"Browser bridge","instance_label":"Firefox","kinds":[{"kind":"browser.window","continuity":"session","display_name":"Browser window"},{"kind":"browser.tab","continuity":"session","display_name":"Browser tab"}],"can_focus":true}}
```

```
{"jsonrpc":"2.0","id":1,"result":{"method":"hello","protocol":{"major":0,"minor":1},"session":{"role":"provider","epoch":1},"operations":["provider.snapshot","provider.changes","provider.status","goodbye"],"filter_fields":["kind","app","provider"],"kinds":[{"kind":"browser.window","continuity":"session","display_name":"Browser window"},{"kind":"browser.tab","continuity":"session","display_name":"Browser tab"}]}}
```

It sends its snapshot, one part, and its status. Neither is answered:

```
{"jsonrpc":"2.0","method":"provider.snapshot","params":{"part":0,"last":true,"things":[{"local_id":"window-2","details":{"title":"StopBath","kind":"browser.window","application":{"bundle_identifier":"org.mozilla.firefox","display_name":"Firefox"},"focusable":{"state":"focusable"}}},{"local_id":"tab-31","parent_local_id":"window-2","details":{"title":"StopBath / Actions","kind":"browser.tab","application":{"bundle_identifier":"org.mozilla.firefox","display_name":"Firefox"},"focusable":{"state":"focusable"},"metadata":[{"name":"url","value":"https://github.com/example/stopbath/actions","searchable":true}]}}]}}
{"jsonrpc":"2.0","method":"provider.status","params":{"status":{"state":"healthy"}}}
```

A consumer says hello. Its welcome lists the kinds the live provider declared:

```
{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"tfii"}}
```

```
{"jsonrpc":"2.0","id":1,"result":{"method":"hello","protocol":{"major":0,"minor":1},"session":{"role":"consumer"},"operations":["things.list","things.search","things.get","things.focus","providers.list","changes.subscribe"],"filter_fields":["kind","app","provider"],"kinds":[{"kind":"browser.window","continuity":"session","display_name":"Browser window"},{"kind":"browser.tab","continuity":"session","display_name":"Browser tab"}]}}
```

It subscribes, and receives the answer, then the snapshot at sequence 2,
since the provider's snapshot made two changes:

```
{"jsonrpc":"2.0","id":2,"method":"changes.subscribe","params":{}}
```

```
{"jsonrpc":"2.0","id":2,"result":{"method":"changes.subscribe"}}
{"jsonrpc":"2.0","method":"changes.event","params":{"sequence":2,"change":{"change":"snapshot","part":0,"last":true,"things":[{"id":"14:browser-bridge/s1/tab-31","provider":"browser-bridge","parent":"14:browser-bridge/s1/window-2","details":{"title":"StopBath / Actions","kind":"browser.tab","application":{"bundle_identifier":"org.mozilla.firefox","display_name":"Firefox"},"focusable":{"state":"focusable"},"metadata":[{"name":"url","value":"https://github.com/example/stopbath/actions","searchable":true}]}},{"id":"14:browser-bridge/s1/window-2","provider":"browser-bridge","details":{"title":"StopBath","kind":"browser.window","application":{"bundle_identifier":"org.mozilla.firefox","display_name":"Firefox"},"focusable":{"state":"focusable"}}}]}}}
```

It searches, then lists one Thing at a time with a cursor:

```
{"jsonrpc":"2.0","id":3,"method":"things.search","params":{"query":"actions","limit":5}}
```

```
{"jsonrpc":"2.0","id":3,"result":{"method":"things.search","results":[{"thing":{"id":"14:browser-bridge/s1/tab-31","provider":"browser-bridge","parent":"14:browser-bridge/s1/window-2","details":{"title":"StopBath / Actions","kind":"browser.tab","application":{"bundle_identifier":"org.mozilla.firefox","display_name":"Firefox"},"focusable":{"state":"focusable"},"metadata":[{"name":"url","value":"https://github.com/example/stopbath/actions","searchable":true}]}},"context":"Firefox · StopBath · Browser tab"}]}}
```

```
{"jsonrpc":"2.0","id":4,"method":"things.list","params":{"limit":1}}
```

```
{"jsonrpc":"2.0","id":4,"result":{"method":"things.list","things":[{"id":"14:browser-bridge/s1/tab-31","provider":"browser-bridge","parent":"14:browser-bridge/s1/window-2","details":{"title":"StopBath / Actions","kind":"browser.tab","application":{"bundle_identifier":"org.mozilla.firefox","display_name":"Firefox"},"focusable":{"state":"focusable"},"metadata":[{"name":"url","value":"https://github.com/example/stopbath/actions","searchable":true}]}}],"next_cursor":"1.1"}}
```

```
{"jsonrpc":"2.0","id":5,"method":"things.list","params":{"limit":1,"cursor":"1.1"}}
```

```
{"jsonrpc":"2.0","id":5,"result":{"method":"things.list","things":[{"id":"14:browser-bridge/s1/window-2","provider":"browser-bridge","details":{"title":"StopBath","kind":"browser.window","application":{"bundle_identifier":"org.mozilla.firefox","display_name":"Firefox"},"focusable":{"state":"focusable"}}}]}}
```

No `next_cursor` in the last answer: the listing is complete.

The consumer focuses the tab. The daemon asks the provider, which answers, and
the daemon passes the outcome on:

```
{"jsonrpc":"2.0","id":6,"method":"things.focus","params":{"id":"14:browser-bridge/s1/tab-31"}}
```

```
{"jsonrpc":"2.0","id":1,"method":"provider.focus","params":{"local_id":"tab-31"}}
```

```
{"jsonrpc":"2.0","id":1,"result":{"method":"provider.focus","outcome":{"result":"focused"}}}
```

```
{"jsonrpc":"2.0","id":6,"result":{"method":"things.focus","outcome":{"result":"focused"}}}
```

The consumer lists providers. The two enabled window providers have never
connected, so they are listed by id with no sessions:

```
{"jsonrpc":"2.0","id":7,"method":"providers.list","params":{}}
```

```
{"jsonrpc":"2.0","id":7,"result":{"method":"providers.list","providers":[{"provider_id":"browser-bridge","display_name":"Browser bridge","sessions":[{"instance_label":"Firefox","status":{"state":"healthy"}}]},{"provider_id":"macos-windows","display_name":"macos-windows","sessions":[]},{"provider_id":"win32-windows","display_name":"win32-windows","sessions":[]}]}}
```

The provider reports the tab closed, and the subscriber sees it removed:

```
{"jsonrpc":"2.0","method":"provider.changes","params":{"changes":[{"change":"removed","local_id":"tab-31"}]}}
```

```
{"jsonrpc":"2.0","method":"changes.event","params":{"sequence":3,"change":{"change":"removed","id":"14:browser-bridge/s1/tab-31"}}}
```

The provider says goodbye; the daemon closes its connection and removes its
remaining Thing:

```
{"jsonrpc":"2.0","method":"goodbye","params":{}}
```

```
{"jsonrpc":"2.0","method":"changes.event","params":{"sequence":4,"change":{"change":"removed","id":"14:browser-bridge/s1/window-2"}}}
```

The tab's id is now not found, and the earlier cursor is no longer current:

```
{"jsonrpc":"2.0","id":8,"method":"things.get","params":{"id":"14:browser-bridge/s1/tab-31"}}
```

```
{"jsonrpc":"2.0","id":8,"error":{"code":-32000,"message":"no live Thing has this id","data":{"reason":"not_found"}}}
```

```
{"jsonrpc":"2.0","id":9,"method":"things.list","params":{"limit":1,"cursor":"1.1"}}
```

```
{"jsonrpc":"2.0","id":9,"error":{"code":-32602,"message":"the cursor is not a current one this daemon gave; list again from the start"}}
```

The consumer says goodbye and the daemon closes the connection:

```
{"jsonrpc":"2.0","method":"goodbye","params":{}}
```
