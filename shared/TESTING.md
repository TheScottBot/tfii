# Testing: shared

From the repository root, as the checks stage `rust-tests` runs them with
the rest of the workspace, or one crate at a time:

| Crate | Command | What it covers |
|---|---|---|
| `tfii-protocol` | `cargo test --locked -p tfii-protocol` | the codec against every example (a Thing's `position` among them, protocol 0.3) and every refusal, round trip strictness, bounds |
| `tfii-client` | `cargo test --locked -p tfii-client` | the clients against a scripted daemon, write timeouts, independent probes |
| `tfii-provider-support` | `cargo test --locked -p tfii-provider-support` | what both window providers share: the coalescing rule (held updates, held removals and their deadlines, the order of a due batch), every line's event name and shape byte for byte, the counts and when they change, and each `SessionEnd` category; the providers' own suites test them in use |
| `tfii-provider-contract` | `cargo test --locked -p tfii-provider-contract` | the provider double passes the suite, the suite catches each planted breach, and `SpawnedChild` stops and reaps a child when its test panics |
| `tfii-rust-codegen`, `tfii-swift-codegen` | `cargo test --locked -p tfii-rust-codegen -p tfii-swift-codegen` | the schema rules, each breach planted, the schema reading the Swift and C# generators share (names, literals, wrapping, object field order, choice selection), and generation |
| `tfii-csharp-codegen` | `cargo test --locked -p tfii-csharp-codegen` | the C# names, each shape on the small schema it shares with the Swift generator's tests (`shared/rust/tfii-rust-codegen/testdata/small-schema.json`), extended for C# (closed records, choices by discriminator or present key, bounded strings, integers and lists, enumerations), each name clash refused, and generation from the committed schema |
| `tfii-repository-checks` | `cargo test --locked -p tfii-repository-checks` | each check against planted violations, and commit messages |
| `tfii-tray-icon` | `cargo test --locked -p tfii-tray-icon` | golden images per size and theme, legibility and the muted rule; the app icon's iconset names and PNG files decoding to the renderer's exact pixels |
| `tfii-drawn-panel`, `tfii-drawn-panel-ffi` | `cargo test --locked -p tfii-drawn-panel -p tfii-drawn-panel-ffi` | golden frames for every theme and state at 100% and 200%, rows of two and three lines centred without overlap and evenly spaced, the selected row whole at every scroll position, a browser tab's neighbours on their own line with its arrows drawn from the theme's font alone, the marks before them unseen and its neighbours in their places whichever way their titles run, time and memory bounds, and the C ABI, including lending and the displayable text rule as the panels call them (`tests/panel_rules_abi.rs`) |
| `tfii-displayable-text` | `cargo test --locked -p tfii-displayable-text` | the cases every consumer runs (`testdata/displayable-cases.json`), the default ignorable code points, property tests, and the variation selector tables: exactly what the vendored Unicode files in `data/` generate, and a selector kept after a base exactly when those files register the pair (ASCII apart, a keycap's U+FE0F only), over every registered base and every selector and over the whole of Unicode |
| `tfii-configuration` | `cargo test --locked -p tfii-configuration` | the configuration file's place on each platform, a missing file and a link to nothing, a valid one, each refusal and each bound, at most one byte read past the size bound, a named pipe refused without waiting, the last good copy written whole and removed, in temporary folders; the schema, read by a validator of the keywords it uses, judging the sample files in `shared/configuration/examples` and generated documents as the reader does, and its host rule pattern refusing exactly the characters the reader refuses |
| `tfii-program-identity` | `cargo test --locked -p tfii-program-identity` | the rule for what started a program, on facts given by a double; and on macOS its real answers about children of the test's own: the right program, another identifier, another certificate, none, a file replaced or removed, a program ended, and a process that becomes another program. No certificate, keychain or browser is used |
| `tfii-foreground-lending` | `cargo test --locked -p tfii-foreground-lending` | which process is lent the foreground before a focus (the live session of the Thing's own provider, never process 0 or `ASFW_ANY`, none when unknown or ambiguous), through a recording lender double; on Windows, that the every process value is `ASFW_ANY` |

`tfii_provider_contract::spawned_child::SpawnedChild` is the one guard every
Rust test that starts a process holds it in (T21); the repository's
TESTING.md gives the rule.

The repository checks themselves run as the stage `repository`, which also holds
`theme/thyme.json` to the digest of its release in `theme/SHA256SUMS`. CI
runs Miri over `tfii-protocol` and fuzzes `decode_line`, `render_frame` and
`font_bytes` on every push. The Windows experiment kit is tested by the
stage `experiment-kit` on Windows; the kit's README says which tests run
only on a runner and which parts of the rerun only a person can check. The
same stage runs `Test-TestBuildKit.ps1` for the Windows test build kit
(T25, `experiments/windows/test-build`), with hidden Windows PowerShell
processes standing in for the three programs: the process record, stop
touching only the processes it recorded, the CLI runner's time limit,
start's refusals and its clean up after a failed start, titles and an
unkept query's standard error kept only as descriptions, the bundle
redacted, and every path it writes inside its folder. The try
itself, with the real daemon, provider and CLI on a Windows desktop, is
checked only by the author running it. The
repository's TESTING.md lists every stage.
