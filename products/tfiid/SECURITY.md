# Security: tfiid

The daemon is the trust boundary the rest of tfii crosses. The threat model,
the accepted risk and the limitations for the whole of tfii are in the
repository's SECURITY.md; this adds what the daemon itself enforces.

- **The socket.** Its folder is created with mode 0700 and checked without
  following a link; the socket has mode 0600; one daemon per folder holds an
  exclusive lock (shared/protocol/TRANSPORT.md).
- **Every peer.** Its user id is read from the connection and compared with
  the daemon's own; any other user is refused before a line is read.
- **Every line.** Bounded before it is parsed, decoded strictly against the
  schema, and refused with a category when it breaks it; every value has a
  bound.
- **Providers.** Only enabled provider ids are accepted, and an owned
  provider's id admits one session at a time, so nothing can claim to be the
  window provider while the real one is connected. Another process of the
  user can when it is not. A provider's hello cannot make it owned.
- **No network.** It binds only the Unix socket; a test checks with `lsof`
  that it holds no Internet socket.
- **No process.** It starts nothing, and a test scans its sources for any
  call that would.
- **No permission.** It reads and focuses nothing itself, so it must never
  hold Accessibility (section 22).
