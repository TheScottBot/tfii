# Security: shared

What `shared` holds that guards a boundary:

- **The codec** refuses a line longer than the schema's bound before parsing
  it, refuses unknown fields, methods and values, and requires every decoded
  message to encode back to its line. It is fuzzed and run under Miri.
- **The generators** refuse a schema in which any value is unbounded, so no
  generated type can carry an unbounded value.
- **The drawn panel renderer** takes fonts and text from outside, and is
  fuzzed over both; a fault inside it is returned as a status, never crossing
  into the app.
- **The repository checks** confine `unsafe` to the listed platform crates.

The repository's SECURITY.md has the threat model and the accepted risks.
