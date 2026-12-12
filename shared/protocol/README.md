# The tfii protocol

`tfii-protocol.schema.json` is the single source of every message and type
that crosses a process boundary (specification section 3). Every language's
types are generated from it, and CI fails when a generated file differs from
its generator's output. The schema is provisional until it is frozen at WE5.

## Wire format

JSON-RPC 2.0, one message per line, each line ending in a line feed (WD4).

- A line longer than `x-tfii-max-message-bytes`, not counting its line feed,
  is refused before it is parsed.
- A line must be UTF-8 and a single JSON object.
- Unknown fields, unknown methods and missing required fields are refused at
  every level, and every value has a bound in the schema.
- Request ids are integers. A response to a line whose id could not be read
  carries a null id.
- A successful result names the method it answers in its own `method` field,
  so a response decodes on its own and a client checks it matches the request.
- Errors use the JSON-RPC codes: `-32700` for a line that is not UTF-8 JSON,
  `-32600` for JSON that is no kind of message or a line over the limit,
  `-32601` for an unknown method, `-32602` for a known method whose message
  breaks the schema, and `-32000` for a refusal, with its `RefusalReason` in
  `data.reason`. Notifications are never answered, even when refused.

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
