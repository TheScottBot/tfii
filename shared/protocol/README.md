# The tfii protocol

`tfii-protocol.schema.json` is the single source of every message and type
that crosses a process boundary (specification section 3). Every language's
types are generated from it, and CI fails when a generated file differs from
its generator's output. The schema was frozen at WE5 on 13 December 2026; a change needs a
specification revision and, where it breaks a peer, a new protocol version.
Two additive changes have been approved since, each in a new minor version:
a session's `process_id` in the `providers.list` result (0.2, revision 28)
and a Thing's `position` among its siblings (0.3, revision 29).

Where the socket lives, who may connect, the session lifecycles of both roles
and every bound are in [TRANSPORT.md](TRANSPORT.md).

## The contract and its owner

This folder owns the tfii protocol, and this README with TRANSPORT.md is its
contract document (WE10, datum 0.12). It holds the definition, the schema,
and the examples every language checks against. Nothing elsewhere restates
it: the Rust types in `shared/rust/tfii-protocol`, the Swift types in
`products/tfii-panel/Sources/TfiiProtocol` and the TypeScript types in
`products/browser-bridge/extension/src/generated` are generated from it, and
the repository checks fail if any differs from its generator's output. Every
product implements the contract and owns none of it; a change is a
specification revision made here.

## Wire format

JSON-RPC 2.0, one message per line, each line ending in a line feed (WD4).

- A line longer than `x-tfii-max-message-bytes`, not counting its line feed,
  is refused before it is parsed.
- A line must be UTF-8 and a single JSON object.
- Unknown fields, unknown methods and missing required fields are refused at
  every level, and every value has a bound in the schema.
- Null is allowed only as the id of an error response. An optional field is
  left out, never written as null, and an error response always has an id.
- A request whose id is null is refused with `-32600` and answered with the
  null id. It is not a notification, which has no id at all.
- An integer is written as a plain integer, with no fraction, no exponent and
  never as `-0`, so `1.0`, `1e2` and `-0` are refused with `-32602`.
- A decoded message must encode back to the line it came from, compared as
  JSON values, so key order and whitespace do not matter. This catches what a
  generated decoder can read but the schema forbids: an unknown key beside a
  tag, a tag written as a number, a list where an object belongs, or null for
  an absent field. A line that fails the round trip is refused with `-32602`,
  like any other break of the schema in a request, notification or response.
- Request ids are integers. A response to a line whose id could not be read
  carries a null id.
- A successful result names the method it answers in its own `method` field,
  so a response decodes on its own and a client checks it matches the request.
- Errors use the JSON-RPC codes: `-32700` for a line that is not UTF-8 JSON,
  `-32600` for JSON that is no kind of message or a line over the limit,
  `-32601` for an unknown method, `-32602` for a known method whose message
  breaks the schema, and `-32000` for a refusal, with its `RefusalReason` in
  `data.reason`. Notifications are never answered, even when refused.
- Known difference in refusal code only: the Rust and Swift codecs refuse
  the same lines, but name different errors for very deep nesting. Swift
  refuses nesting deeper than 512 levels as `-32700` before decoding, where
  Rust reports the schema error it meets first, usually `-32602` for an
  unknown member. Rust refuses an `id` nested 128 levels or more, counting
  the message object, as `-32700` (serde_json's recursion limit), where
  Swift gives `-32602`. No message the schema allows nests that deep.

## Version rules

The schema's `x-tfii-protocol-version` holds a major and a minor number.

- Every connection's first request is `hello`, carrying the peer's version.
- Peers with different major versions cannot talk. The daemon refuses the
  hello with the reason `unsupported_version`.
- Peers with the same major version talk at the lower of their two minor
  versions, which the hello result states.
- A minor version only adds: a new method, a new optional field, a new
  alternative in a choice, or a new value in an enumeration. Because unknown
  fields and values are refused, a peer never sends anything newer than the
  negotiated minor version.
- Anything else, including a new required field, a removed field, or a
  tighter or looser bound, is a new major version.

## Rules the schema itself must meet

`tfii-rust-codegen` refuses to generate from a schema that breaks these, and
its unit tests plant each breach:

- Every object sets `additionalProperties` to false.
- Every string has `maxLength`, unless it is a constant or an enumeration.
- Every integer is its own definition in `$defs`, with `minimum` and `maximum`
  within plus or minus 9,007,199,254,740,991, the range every JSON reader
  holds exactly. Floating point numbers are not used.
- Every array is its own definition in `$defs`, with `maxItems` and items that
  name another definition.
- An object or a `oneOf` inside another object is its own definition in
  `$defs`. An object may also be a direct alternative of a defined `oneOf`.
- `pattern` is not used.

These keep every bound enforceable by the generated Rust: `typify` checks
string lengths itself, and the generator substitutes the types in
`tfii_protocol::bounded` for each integer and array definition, with the
limits read from the schema.

## Examples

`examples/valid-messages.ndjson` holds one valid message per line, covering
every method, every result and each alternative of every choice. Each
language's tests decode and re-encode every line.

## Regenerating the Rust types

From the repository root:

```
cargo run --quiet --package tfii-rust-codegen > shared/rust/tfii-protocol/src/generated.rs
```
