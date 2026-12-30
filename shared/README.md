# shared

What every product builds (the engineering datum's Module B): it depends on
nothing in any product, and encodes no product's meaning.

| Path | What it is |
|---|---|
| `protocol/` | the tfii protocol: the schema, the transport contract and examples; the contract document is its README |
| `rust/tfii-protocol` | Rust types generated from the schema, and the bounded codec |
| `rust/tfii-client` | the Rust client library: connect, hello, call and subscribe |
| `rust/tfii-provider-contract` | the provider contract suite, with a daemon double and a provider double |
| `rust/tfii-rust-codegen`, `rust/tfii-swift-codegen` | the generators of the Rust and Swift protocol types |
| `rust/tfii-repository-checks` | the tree wide checks |
| `rust/tfii-licence-notices` | writes the licences of every crate linked into a release's programs |
| `rust/remap-builder-paths.sh` | keeps the builder's folders out of what a build makes |
| `rust/tfii-tray-icon` | the tray icon, drawn into a pixel buffer, and the app icon's PNG images from the same drawing; pure |
| `rust/tfii-drawn-panel` | the drawn panel's renderer; pure |
| `rust/tfii-drawn-panel-ffi` | the C ABI over both, linked into the panel apps |
| `theme/` | the theme format and the built in themes |
| `experiments/windows/` | the Windows experiment kit |
| `docs/evaluation/` | the Plan stage record shared by every product |

## Building

Each crate builds from inside its own folder, or from the root with
`cargo build --locked --workspace`. The generated types are regenerated as
`protocol/README.md` says, and the repository checks fail when they drift.

## Where it came from

Written for WE1 and WE2 onwards, from the specification. Records of the
Plan stage, the reference implementations read and every dependency are in
`docs/evaluation/ACTUAL_CONTRACT_EVALUATION.md`.
