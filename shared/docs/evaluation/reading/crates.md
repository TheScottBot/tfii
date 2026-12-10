Read by delegate on 10 December 2026; see `../ACTUAL_CONTRACT_EVALUATION.md` for how each claim was obtained. Paths under `/private/tmp` were the agent's scratch directory at the time and are not kept.

# Plan-stage dependency reading

Retrieved: 10 December 2026. Toolchain on this machine: Rust 1.100.1, cargo 1.100.1, Swift 6.4.2 (command line tools only), Node 26.14.0, pnpm 12.26.0.

Sources used for every crate: the crates.io API (`https://crates.io/api/v1/crates/<name>`, fields `max_stable_version`, version `created_at`, `license`, `downloads`), `cargo info <name>`, the GitHub API (`gh api repos/OWNER/NAME`, `/commits?per_page=1`, `/contributors`), and the published source unpacked in `~/.cargo/registry/src`. npm data from `npm view <pkg> --json`. Where a statement says "probe", it was compiled and run on this machine in a throwaway project under `/private/tmp/claude-501/s/582141600964/scratchpad/plan-reading/probe-*`. "Deps" means the number of distinct crates in `cargo tree -e normal` excluding the probe crate itself, with the feature set stated.

Project licence is MIT, so any MPL-2.0 or Apache-2.0-only runtime dependency is flagged.


## 1. Objective-C and macOS framework bridging

### objc2 (core runtime bindings)
- Latest: 0.6.5, released 2026-10-05. https://crates.io/crates/objc2 , https://docs.rs/objc2/0.6.5
- Behaviour: Objective-C runtime bindings, `msg_send!`, `define_class!`, `Retained<T>` reference counting, autorelease pools, exception catching (feature `exception`).
- Licence: MIT.
- Maintenance: repo https://github.com/madsmtm/objc2 not archived, last commit 2026-12-10 ("Fix frameworks_list.md"), 123 open issues plus PRs. Dominant maintainer madsmtm (3241 commits), then SSheldon (original `objc` author). Effectively one active maintainer: bus factor risk, but extremely widely used (81 million recent downloads; winit, wgpu, tauri ecosystems).
- Size: crate 277 KB; small dependency tree (objc2-encode, optional exception helper).
- Platform: macOS, iOS, tvOS, watchOS, visionOS; GNUstep features exist. MSRV 1.71.
- Security: FFI by nature; message sends are `unsafe` unless the generated binding marks them safe. Type encodings are checked in debug builds (can be disabled with `disable-encoding-assertions`).
- Tests: needs macOS runner; logic beyond FFI should be behind a trait so it can be tested without a GUI session.
- Replacement cost: high once AppKit code is written against it; but it is the de facto standard, so low risk of needing to replace.

### objc2-foundation, objc2-app-kit, objc2-core-foundation, objc2-core-graphics
- objc2-foundation 0.3.2, released 2025-10-04, MIT. https://crates.io/crates/objc2-foundation
- objc2-app-kit 0.3.2, released 2025-10-04, Zlib OR Apache-2.0 OR MIT. https://crates.io/crates/objc2-app-kit
- objc2-core-foundation 0.3.2, released 2025-10-04, Zlib OR Apache-2.0 OR MIT.
- objc2-core-graphics 0.3.2, released 2025-10-04, Zlib OR Apache-2.0 OR MIT.
- Behaviour: auto-generated bindings from the Apple SDK headers (header-translator), fine-grained Cargo features per header (objc2-app-kit has 307 default-on features; turn defaults off and select).
- Note: the framework crates have not had a release since October 2025 although the repo is very active (the 0.3.x line is still current; check before planning whether a 0.4 is imminent).
- Size: objc2-app-kit with default features: 15 crates. With default features off it is much smaller.
- Same maintainer and repo as objc2.

### objc2-application-services (Accessibility: AXUIElement, AXObserver)
- Latest: 0.3.2, released 2025-10-04. https://crates.io/crates/objc2-application-services , https://docs.rs/objc2-application-services/0.3.2
- Licence: Zlib OR Apache-2.0 OR MIT.
- Downloads 537k total; much less used than AppKit bindings.
- What it exposes (read from `src/generated/HIServices/AXUIElement.rs` in the published crate):
  - Free functions: `AXIsProcessTrusted`, `AXIsProcessTrustedWithOptions`, `AXAPIEnabled`, `AXMakeProcessTrusted`.
  - `AXUIElement` as a CoreFoundation type (`cf_type!`, retained via `CFRetained<AXUIElement>`), with methods `new_application(pid)`, `new_system_wide()`, `copy_attribute_names`, `copy_attribute_value`, `attribute_value_count`, `copy_attribute_values`, `is_attribute_settable`, `set_attribute_value`, `copy_multiple_attribute_values`, `copy_parameterized_attribute_names`, `copy_parameterized_attribute_value`, `copy_action_names`, `copy_action_description`, `perform_action`, `copy_element_at_position`, `pid`, `set_messaging_timeout`, `post_keyboard_event`.
  - `AXObserver` with `create`, `create_with_info_callback`, `add_notification`, `remove_notification`, `run_loop_source`. Callback types `AXObserverCallback` and `AXObserverCallbackWithInfo` are `unsafe extern "C-unwind" fn`.
  - `AXTextMarker`, `AXTextMarkerRange`, `AXValue` (`AXValueCreate`, `AXValueGetValue`), `AXError` newtype.
  - The raw C names (`AXUIElementCopyAttributeValue` etc.) are also exported.
- Safety: every one of these methods is `pub unsafe fn` (30 `unsafe fn` in AXUIElement.rs). Memory management is handled (CFRetained), arguments are typed (`&CFString`, `&CFType`), but out-parameters are `NonNull<*const CFArray>` style and callers must wrap them. So: typed but not safe. A small in-house safe wrapper is needed.
- Gaps: the string constants (`kAXFocusedUIElementAttribute`, `kAXFocusedWindowChangedNotification`, etc.) are not exposed, because they are `CFSTR` macros in the headers. Only bitflag constants such as `AXMenuItemModifiers` exist in `AXAttributeConstants.rs`. You construct them yourself (`CFString::from_static_str("AXFocusedUIElement")`). GitHub issue madsmtm/objc2#624 "No `AXUIElement`" is closed (resolved by this crate).
- Feature gotcha (probe): `AXObserver::create` is gated on `#[cfg(all(feature = "AXError", feature = "libc"))]`; it is missing unless you enable `libc`.
- Probe `probe-ax`: features `std, HIServices, AXUIElement, AXError, AXAttributeConstants, AXNotificationConstants, libc` plus objc2-core-foundation `CFString, CFRunLoop, CFArray, CFDictionary`. Compiled and ran: `AXIsProcessTrusted()` returned false (terminal not trusted), `AXUIElement::new_system_wide()` returned a valid pointer, `AXObserver::create(own pid, ...)` returned `AXError(0)`. Deps: 4 (bitflags, libc, objc2-application-services, objc2-core-foundation).
- Tests: AX calls need a logged-in GUI session with Accessibility permission granted; CI cannot grant TCC permission. Keep AX behind a trait and test logic with fakes; run a manual or self-hosted smoke test.
- Replacement cost: low if wrapped behind an in-house module; the C API is stable and small.

### core-foundation, core-graphics, cocoa (servo/core-foundation-rs)
- core-foundation 0.10.1, released 2025-05-26, MIT OR Apache-2.0. https://crates.io/crates/core-foundation
- core-graphics 0.25.0, released 2025-05-27, MIT OR Apache-2.0.
- cocoa 0.27.0, released 2026-09-07, MIT OR Apache-2.0. The README and `src/lib.rs` say: "This crate has been deprecated in favour of the `objc2` crates." `src/appkit.rs` carries `#![deprecated = "use the objc2-app-kit crate instead"]`.
- Repo https://github.com/servo/core-foundation-rs: not archived, last commit 2026-11-01 ("CI: no more macos-14 runners"), 108 open issues plus PRs. Maintenance mode: CI upkeep, few feature changes.
- core-foundation is still hugely depended on (622 million downloads) and is fine as a transitive dependency, but there is no reason to start new code on it when objc2-core-foundation exists. Mixing the two means two different CFString types and conversion via raw pointers.
- None of these crates expose AXUIElement.

### accessibility and accessibility-sys (eiz)
- Both 0.2.0, released 2025-03-22, licence string "MIT / Apache-2.0". https://crates.io/crates/accessibility , https://github.com/eiz/accessibility
- Repo: not archived, last commit 2026-01-01, 4 open issues, 93 stars; maintainers eiz (28 commits), tmandry (8).
- accessibility-sys: raw `extern` declarations including `AXObserverCreate`, `AXObserverAddNotification`, and the attribute, role, action and notification constants as `&str` (for example `kAXFocusedUIElementAttribute: &str = "AXFocusedUIElement"`). Depends on core-foundation-sys 0.8.
- accessibility: a genuinely safe wrapper (`AXUIElement::system_wide()`, `application(pid)`, `attribute(&AXAttribute<T>) -> Result<T, Error>`, `set_attribute`, `perform_action`, tree walker, finder). Read from `src/ui_element.rs`. It does not wrap AXObserver at all (no observer API in the published source). It depends on deprecated `cocoa` 0.26 and on `objc` 0.2 (the old, unmaintained crate), plus core-foundation 0.10 and thiserror 1.
- Verdict: the only crate that exposes AXUIElement safely, but it is low activity, has no observer support, and drags in the deprecated servo/objc stack. Useful as a reference for constants and API shape, not as a dependency.

### macos-accessibility-client
- 0.0.2, released 2026-01-18, Apache-2.0, repo on Codeberg (fresskoma). Only permission checking helpers. Apache-2.0 only. Not needed.

### Area 1 recommendation
Use objc2 + objc2-foundation + objc2-app-kit + objc2-core-foundation + objc2-application-services (default features off, enable only what is used, remember `libc` for AXObserver). Write a thin in-house safe wrapper module over the `unsafe fn` AX API (this is where the unsafe allowlist lives), copying the needed string constants. Avoid cocoa (deprecated) and the eiz accessibility crates (old objc stack, no observer).


## 2. Fuzzy matching

Probe `probe-fuzzy`: 4712 short macOS names (contents of /Applications, /System/Applications, /usr/bin, /usr/sbin, /usr/libexec, CoreServices, Frameworks, PrivateFrameworks, PreferencePanes, extensions stripped, length up to 40). Ten queries: `sf term sysprf actmon xcd safri pref fndr kc ssh`. Release build, Apple Silicon, single thread. Total time for all ten queries including sort (second run): nucleo-matcher 1.58 ms, frizbee 0.54 ms, frizbee with `max_typos: Some(1)` 1.18 ms, fuzzy-matcher SkimMatcherV2 2.37 ms, sublime_fuzzy 20.5 ms. All are far below a frame budget at 5,000 items, so speed does not decide the choice; ranking and licence do.

Ranking observations (top results):
- `safri`: nucleo puts "Safari" first; frizbee and skim put "safaridriver", "safarimcp" before "Safari". sublime puts "safarimcp" first.
- `sf`: nucleo "SFSymbols" first (word-start bonus on capitals); frizbee and skim "sfltool", "sftp".
- `term`: all good ("Terminal" first) except sublime ("MiniTerm" first).
- `kc`, `xcd`, `ssh`, `pref`, `fndr`: nucleo, frizbee, skim near identical; sublime noticeably worse (`ssh` gives "ssh-sk-helper" first; `kc` gives "krb5-config" first).
- Nucleo gave the most natural results for short queries in this sample (prefers shorter, word-boundary matches); frizbee and skim close behind.

### nucleo and nucleo-matcher (helix-editor)
- nucleo 0.5.0, released 2024-04-02; nucleo-matcher 0.3.1, released 2024-02-20. https://crates.io/crates/nucleo-matcher , https://github.com/helix-editor/nucleo
- Licence: MPL-2.0. Red flag for an MIT project: MPL-2.0 is file-level copyleft. Using it unmodified as a dependency is permitted and the project can stay MIT, but any modification to nucleo files must be published under MPL-2.0, binary distributors must make the MPL source available, and the licence must be listed in third-party notices. Many MIT-only policies exclude it; decide explicitly in cargo-deny.
- Behaviour: fzf-style Smith-Waterman scoring with bonuses, Unicode normalisation and grapheme handling, pattern syntax (`^ $ ' !`), `Pattern::match_list`. nucleo adds a threaded incremental worker.
- Maintenance: repo not archived, last commit 2026-06-22 ("doc: Fix a typo"), 33 open issues plus PRs; no release since April 2024 (latest GitHub release tag nucleo-v0.4.0 2024-02-20). Owners: archseer, pascalkuthe, the-mikedavis. Low activity but used by Helix and a fork `atuin-nucleo-matcher` exists.
- Deps: memchr; unicode-segmentation optional. Very small.
- Platform: pure Rust, all platforms.

### frizbee (saghen)
- 0.13.0, released 2026-08-13. https://crates.io/crates/frizbee , https://github.com/saghen/frizbee
- Licence: MIT.
- Behaviour: SIMD Smith-Waterman with affine gaps, optional typo resistance (`max_typos`), fzf-like query syntax (`'foo ^foo foo$ !foo`), parallel matching, radix sort of results. README claims about 4x faster than nucleo on its benchmarks (Ryzen, x86 AVX); my probe on Apple Silicon showed about 3x.
- Platform: has NEON backends (`src/smith_waterman/backend/neon.rs`, `src/prefilter/backend/neon.rs`), plus SSE/AVX and scalar; WASM SIMD128. MSRV 1.89, edition 2024.
- Maintenance: last commit 2026-11-18, 5 open issues plus PRs, 604 stars; saghen 394 commits, stefanboca 33. Used by blink.cmp, atuin, television, skim, fff. Single main maintainer.
- Deps: zero required (serde optional). Tests in repo use proptest and compare against nucleo.
- Note: `neo_frizbee` (0.13.3, 2026-09-21) is a separate fork published by dmtrKovalenko pointing at the same repo URL. Use `frizbee` (owner saghen).
- Security: contains SIMD `unsafe`; `safe_read` feature exists.

### fuzzy-matcher (skim algorithm)
- 0.3.7, released 2020-10-04, MIT. https://crates.io/crates/fuzzy-matcher
- GitHub repo (now skim-rs/fuzzy-matcher) is archived (last commit 2023-11-14). Unmaintained. Deps: thread_local. skim itself (5.9.0, 2026-10-27, MIT, active) now uses frizbee per frizbee's README.

### sublime_fuzzy
- 0.7.0, released 2020-12-19; crates.io licence "non-standard", GitHub reports Apache-2.0. Repo last commit 2020-12-19. Unmaintained, slowest and worst ranking in the probe. Reject.

### Others seen
- norm 0.1.1 (2023-12-12, MIT, fzf v1/v2 ports, last commit 2024-05-27): dormant.
- simsearch 0.4.0 (2026-05-06, MIT): token similarity search, not an fzf-style matcher.
- strsim, rapidfuzz: edit distances, not subsequence fuzzy matching.

### Area 2 recommendation
frizbee (MIT, active, zero deps, fastest, NEON) as first choice; tune its scoring or add a small length or prefix tiebreak if "Safari before safaridriver" matters (check `Config::scoring` and `SortStrategy`). nucleo-matcher is the best ranker out of the box but is MPL-2.0 and has not released since 2024; acceptable only with an explicit licence exception. Drop fuzzy-matcher and sublime_fuzzy (unmaintained).


## 3. Schema-as-source code generation

Test schema used in probes (`probe-schema/schema.json`): a JSON-RPC style request with `additionalProperties: false` at every object, `jsonrpc: {const: "2.0"}`, `id` integer minimum 0, `params` a `oneOf` of two objects discriminated by `method` const (`search` with `query` maxLength 256 and `mode` enum; `activate` with `target` minLength 1 maxLength 64). Draft 2020-12 with `$defs`, plus a draft-07 copy with `definitions`.

### typify (JSON Schema to Rust)
- typify 0.10.2 and cargo-typify 0.10.2, released 2026-11-25. https://crates.io/crates/typify , https://github.com/oxidecomputer/typify
- Licence: Apache-2.0 (build-time code generator; generated code is your own. Apache-2.0 is compatible with distributing an MIT project, but if typify is used as a build-dependency or via `import_types!` macro it is still a dependency to list).
- Maintenance: Oxide Computer; last commit 2026-12-10, 97 open issues plus PRs; main human maintainer ahl (250 commits), heavy dependabot.
- Internally uses schemars 0.8 schema model (`schemars::schema::RootSchema`), so its input model is draft-07 shaped, yet the 2020-12 `$defs` variant produced byte-identical output in the probe.
- Probe results (generated with `TypeSpace::add_root_schema`, then compiled and exercised with serde_json):
  - `additionalProperties: false` becomes `#[serde(deny_unknown_fields)]` on structs and on the internally tagged enum. Unknown field at top level and inside a variant were both rejected.
  - `oneOf` with const discriminator becomes `#[serde(tag = "method")] enum Params { Search {..}, Activate {..} }`. Clean tagged union.
  - `enum` of strings becomes a Rust enum with `Display`, `FromStr`, `TryFrom`.
  - `const: "2.0"` becomes a single-variant enum `RequestJsonrpc::X20`, rejecting "1.0".
  - `maxLength` and `minLength` become newtypes (`ParamsQuery(String)`) with a custom `Deserialize` that checks `value.chars().count()` (Unicode scalar values, not bytes, not UTF-16 units), and rejects with "longer than 256 characters". Note the full string is allocated before the check, so bound the line length upstream as well.
  - `minimum: 0` integer became `u64`.
- JSON-RPC 2.0: expressible nicely. Requests map to a tagged enum on `method`; however real JSON-RPC puts `params` beside `method` (`{"method": "...", "params": {...}}`), which is adjacent tagging (`tag = "method", content = "params"`). Whether typify emits adjacently tagged enums from a schema needs a further probe; my schema put `method` inside params. Responses (`result` xor `error`) can be a `oneOf` of two objects with `required` sets.

### schemars (Rust to JSON Schema, the reverse direction)
- 1.2.3, released 2026-10-12, MIT. https://github.com/GREsau/schemars ; last commit 2026-10-12, single main maintainer GREsau.
- Direction: derive `JsonSchema` on Rust types and emit schema. Useful if Rust is the source of truth and the schema is generated, then fed to TS and Swift generators. Honours `deny_unknown_fields` (emits `additionalProperties: false`) and `#[schemars(length(max = N))]`.

### json-schema-to-typescript (JSON Schema to TS types)
- 16.0.0, released 2026-08-28, MIT, 8 deps. https://www.npmjs.com/package/json-schema-to-typescript , https://github.com/bcherny/json-schema-to-typescript
- Maintenance: last commit 2026-09-06, 143 open issues plus PRs; single maintainer bcherny (claude[bot] has 118 commits).
- Probe: produced `export type Params = Search | Activate;` with `method: "search"` literal discriminators, `jsonrpc: "2.0"`, `Mode = "fuzzy" | "exact"`. With `additionalProperties: false` interfaces are closed; without it, it adds `[k: string]: unknown`. `maxLength` is not represented (types only). No runtime validation: pair with ajv (8.20.0, 2026-04-24, MIT, 4 deps; last commit 2026-04-24, 417 open issues) compiled from the same schema, or with zod (4.6.7, 2026-10-12, MIT, zero deps) via json-schema-to-zod (2.8.1, 2026-04-01, ISC, single maintainer).

### quicktype (JSON Schema to TS, Swift, Rust and more)
- quicktype 26.0.0, released 2026-07-20, Apache-2.0, 16 deps. https://github.com/glideapps/quicktype ; last commit 2026-09-08, 251 open issues plus PRs; main maintainer schani.
- Probe results, all poor for this use:
  - `oneOf` of two objects is merged into one struct with every field optional (`struct Search { method, mode?, query?, target? }`), in Swift, TS and Rust, even with `--no-combine-classes`. The tagged union is lost.
  - Swift output compiled with `swiftc -swift-version 6` and, when run, accepted an unknown field and accepted `{"method":"search","target":"x"}` with no `query`. No deny-unknown, no maxLength, no discriminator enforcement.
  - With `--just-types`, Swift output drops `Codable` and drops the raw value, emitting `case the20` instead of `case the20 = "2.0"`, which would encode the wrong string.
  - Rust output lacks `deny_unknown_fields`.
- Verdict: unsuitable as the generator for a strict protocol.

### Swift Codable alternatives
- apple/swift-openapi-generator 1.14.4 (GitHub release 2026-11-05), Apache-2.0, last commit 2026-11-25, 109 open issues plus PRs; maintainers czechboy0, simonjbeaumont. Input is OpenAPI 3.0.3 or 3.1.0 (JSON Schema embedded under `components.schemas`); can be told to generate only types. Its "Supported OpenAPI features" document lists `oneOf` (with discriminator), `enum`, `additionalProperties`, `discriminator` as supported and `maxLength` as not supported. For `additionalProperties: false` it generates `decoder.ensureNoAdditionalProperties(knownKeys:)` (read in `translateCodable.swift` and swift-openapi-runtime `CodableExtensions.swift`). Requires the OpenAPIRuntime package at runtime; is a SwiftPM plugin or CLI, which should work with command line tools only but I did not build it. Not probed.
- Plain hand-written Swift: Codable ignores unknown keys by default; strict decoding needs a custom `init(from:)` that compares `container.allKeys` with known keys. For a small protocol, hand-writing Swift types plus a golden-file conformance test against the schema fixtures may be cheaper than any generator.

### typeshare (Rust to TS, Swift, Kotlin, Scala, Go)
- typeshare 1.0.5 (2026-01-02) and typeshare-cli 1.13.4 (2025-12-11), MIT OR Apache-2.0. https://github.com/1Password/typeshare ; last commit 2026-01-02, 100 open issues plus PRs. Activity has slowed during 2026.
- Direction: Rust is the source; annotate with `#[typeshare]`. Algebraic enums must be adjacently tagged `#[serde(tag = "type", content = "content")]` (docs/src/usage/annotations.md), which matches the JSON-RPC `method` plus `params` shape. It generates Swift `init(from:)` for those. It does not carry `deny_unknown_fields` or length bounds into Swift or TS.

### ts-rs and specta (Rust to TS only)
- ts-rs 12.0.1 (2026-01-31), MIT. specta stable 1.0.5, active 2.0.0-rc.29 (2026-12-08), MIT. TS only; no Swift.

### Area 3 recommendation
Keep a neutral JSON Schema as the single source. Rust: typify (verified: deny_unknown_fields, tagged unions, enums, length newtypes). TS: json-schema-to-typescript for types plus ajv standalone validation from the same schema for runtime checks. Swift: no generator handled the probe correctly; either hand-write the small set of Codable types with strict `init(from:)` and test against shared JSON fixtures, or evaluate swift-openapi-generator (wrap schema in an OpenAPI 3.1 document) in a follow-up probe. Avoid quicktype.


## 4. Serialisation and wire

### serde and serde_json
- serde 1.0.230, released 2026-12-08; serde_json 1.0.157, released 2026-12-07; both MIT OR Apache-2.0. https://github.com/serde-rs/serde , https://github.com/serde-rs/json ; last commits 2026-12-08 and 2026-12-07; maintainer dtolnay.
- serde_json deps: itoa, memchr, serde_core, zmij (5 crates).
- serde_json has a default recursion limit of 128 (protects against deep nesting stack overflow); keep it enabled (do not enable `unbounded_depth`).

### Bounding a newline-delimited line before parsing
- tokio-util 0.7.20, released 2026-10-09, MIT (tokio repo). `LinesCodec::new_with_max_length(n)`.
- Probe `probe-uds`: server read a 5 byte line, then a 100 byte line with max length 32, then "after". Results: `Ok(5)`, then `Err(MaxLineLengthExceeded)`, then the stream ended; "after" was never delivered. Reason (read in `framed_impl.rs`): after a decoder error `FramedRead` returns `None` once and pauses (tokio issue 3976). The codec itself has an `is_discarding` mode that skips to the next newline, but `FramedRead` stops anyway. So in practice an over-long line terminates the connection, which is a reasonable policy (send a JSON-RPC error, then close). If you want to keep the connection, call the codec directly on a `BytesMut` or write a small custom decoder.
- `LinesCodec` produces `String` and so also validates UTF-8. `max_length` is in bytes.
- Alternative: `AsyncBufReadExt::read_until` on a `take(limit)` reader, hand-rolled.

### JSON-RPC crates
- jsonrpsee 0.26.2, released 2026-11-18, MIT. https://github.com/paritytech/jsonrpsee ; last commit 2026-11-18, 102 open issues plus PRs; maintainer niklasad1 (Parity). Features cover HTTP, WebSocket and WASM transports only; no Unix socket newline-delimited transport out of the box. With `server, macros`: 95 crates (hyper, tower, tracing and others).
- jsonrpc-core 18.0.0, released 2021-07-20: the old Parity crate, superseded by jsonrpsee. Do not use.
- jsonrpc-v2 0.13.0 (2025-01-13): small, low usage.
- tower-lsp 0.20.0 (2023-08-11): LSP-specific framing (Content-Length headers), not NDJSON.
- Recommendation: a hand-written thin layer (about 200 lines: request, notification, response and error envelopes as serde types, generated or hand-written; dispatcher on `method`; the standard error codes -32700, -32600, -32601, -32602, -32603). For a local Unix socket with a handful of methods this is smaller, auditable, and avoids about 95 transitive crates.


## 5. Async runtime and Unix sockets

### tokio
- 1.54.1, released 2026-10-21, MIT. https://github.com/tokio-rs/tokio ; last commit 2026-12-09, 485 open issues plus PRs; maintainers Darksonn, carllerche and others. Large, very well maintained.
- `tokio::net::UnixListener`, `UnixStream::peer_cred() -> io::Result<UCred>`; `UCred` has `uid()`, `gid()`, `pid() -> Option<pid_t>`.
- macOS implementation (read in `src/net/unix/ucred.rs`, `impl_macos`): `getsockopt(SOL_LOCAL, LOCAL_PEEREPID)` for the pid, then `getpeereid()` for effective uid and gid. So on macOS pid is `Some`. Probe result: `UCred { pid: Some(62810), uid: 501, gid: 20 }`.
- Security notes: uid and gid are the peer's effective ids captured at connect time. The pid is a snapshot and subject to pid reuse; do not use pid alone for authorisation. LOCAL_PEEREPID is the "effective" pid (can reflect a delegating process). tokio does not expose the audit token (`LOCAL_PEERTOKEN`), which is what you would need for code-signature checks of the peer; that would need a direct `libc::getsockopt` call.
- Deps for `net, rt, macros, io-util` plus tokio-util codec and futures-util sink and nix: 22 crates in the probe.

### std UnixStream::peer_cred
- Not stable in Rust 1.100.1. Probe compile error: "use of unstable library feature `peer_credentials_unix_socket`", tracking issue rust-lang/rust#42839.

### nix getpeereid
- nix 0.32.0, released 2026-11-14, MIT. https://github.com/nix-rust/nix ; last commit 2026-11-17, 392 open issues plus PRs; maintainers asomers, SteveLauC.
- `nix::unistd::getpeereid(fd) -> Result<(Uid, Gid)>`, needs feature `user`. Probe: `Ok((Uid(501), Gid(20)))`. No pid. Only needed if not using tokio's `peer_cred`; libc (0.2.191, 2026-10-16) alone also suffices.

### Area 5 recommendation
tokio with `net, rt, io-util, macros` (add `rt-multi-thread` only if needed) and tokio-util `codec`. Use `UnixStream::peer_cred()` for uid check; treat pid as informational. Skip nix unless other POSIX calls are needed.


## 6. Testing

### proptest
- 1.12.0, released 2026-10-10, MIT OR Apache-2.0. https://github.com/proptest-rs/proptest ; last commit 2026-10-10, 158 open issues plus PRs; maintainers rexmas, tzemanovic, cameron1024 (original AltSysrq). Deps (default features): 25. Stable Rust, shrinking, regression file persistence.

### cargo-fuzz and libfuzzer-sys
- cargo-fuzz 0.13.2 (2026-06-09), MIT OR Apache-2.0; libfuzzer-sys 0.4.13 (2026-06-04), (MIT OR Apache-2.0) AND NCSA. Repo https://github.com/rust-fuzz/cargo-fuzz last commit 2026-12-07.
- README: "This also needs a nightly compiler since it uses some unstable command-line flags"; libFuzzer only on x86-64 and AArch64 Unix. So yes, nightly is required.
- arbitrary 1.5.0 (2026-10-06), MIT OR Apache-2.0: the input-structuring trait, stable, usable with any of these.

### bolero
- bolero 0.13.7 (2026-10-03), MIT. https://github.com/camshaft/bolero ; last commit 2026-11-09, 57 open issues plus PRs; maintainer camshaft (170 commits). Deps: 28.
- Book page "Works on Rust Stable": `cargo bolero test my_test --sanitizer NONE` does not require nightly; sanitizers require nightly and cargo-bolero then uses `cargo +nightly`. A `bolero::check!()` test also runs as an ordinary `#[test]` with random inputs under plain `cargo test` on stable, which gives property-test coverage in CI and real fuzzing locally.
- Single maintainer, low stars (273).

### quickcheck
- 1.1.0 (2026-02-10), Unlicense OR MIT. Simpler than proptest, weaker shrinking.

### insta
- insta 1.49.0 and cargo-insta 1.49.0, released 2026-10-03, Apache-2.0. https://github.com/mitsuhiko/insta ; last commit 2026-12-07; maintainers mitsuhiko, max-sixty. Deps with `json` feature: 14.
- Licence note: Apache-2.0 only. Dev-dependency only, so not distributed in binaries; compatible, but list it if cargo-deny's licence allow list is MIT-only.

### Area 6 recommendation
proptest for property tests on stable; bolero (or arbitrary plus a stable `#[test]` driver) for parser fuzz targets that run on stable in CI, with optional nightly sanitizer runs locally; insta for snapshot tests of generated types and protocol transcripts. cargo-fuzz only if a nightly toolchain is acceptable for a separate job.


## 7. Lint and check tooling

### cargo-deny
- 0.22.3, released 2026-12-03, MIT OR Apache-2.0. https://github.com/EmbarkStudios/cargo-deny ; last commit 2026-12-08, 87 open issues plus PRs; maintainer Jake-Shadle. Checks licences (allow list, exceptions per crate, e.g. an MPL-2.0 exception for nucleo), bans (duplicate versions, banned crates such as `cocoa` or `objc`), advisories (RustSec database) and sources.
- cargo-audit 0.23.0 (2026-11-10) overlaps with the advisories check. cargo-vet 0.10.4 (2026-12-08) is a supply chain audit tool (heavier process).

### Enforcing an unsafe allowlist
- cargo-geiger 0.14.0, released 2026-10-12, Apache-2.0 OR MIT. Repo moved to https://github.com/geiger-rs/cargo-geiger ; last commit 2026-10-12 ("Release 0.14"), 49 open issues plus PRs; maintainer anderejd. Depends on the `cargo` library crate (^0.96), so it is heavy to build and tends to lag new cargo versions. It reports unsafe usage counts; it does not natively enforce an allowlist.
- Simpler and stronger: workspace `[lints.rust] unsafe_code = "forbid"` in every crate except the one bridging crate, which sets `deny` and uses `#[allow(unsafe_code)]` on the specific module; plus clippy `undocumented_unsafe_blocks` and `multiple_unsafe_ops_per_block` there. A CI grep that fails if `unsafe` appears outside the allowlisted paths is a cheap backstop. cargo-geiger optional for reporting dependency unsafety.

### Duplicate code detection
- jscpd 5.4.3, released 2026-11-08, MIT. npm package is a launcher with platform optional deps (`jscpd-darwin-arm64` etc.); v5 is a Rust engine distributed as a self-contained binary (also on crates.io as `jscpd` 5.4.3). https://github.com/kucherenko/jscpd ; last commit 2026-12-10, 74 open issues plus PRs; single main maintainer kucherenko (1805 commits).
- FORMATS.md lists `rust` (.rs), `swift` (.swift), `typescript` (.ts, .mts, .cts), `tsx`. Duplicates are detected per language; `--cross-formats` groups are described for JavaScript and TypeScript (and embedded formats). It will not find "the same logic in Rust and Swift" across languages; no tool I found does that reliably. Type-2 (renamed identifiers) and Type-3 (near miss) modes exist.

### typescript-eslint
- typescript-eslint 8.75.0, released 2026-12-07, MIT. https://github.com/typescript-eslint/typescript-eslint ; last commit 2026-12-09. eslint 10.16.0 (2026-11-27), MIT.
- Red flag: peerDependencies are `typescript: ">=4.8.4 <6.1.0"` and `eslint: "^8.57.0 || ^9.0.0 || ^10.0.0"`, but npm `latest` for typescript is 7.0.2 (2026-07-08, the native port). Pin TypeScript to 6.0.3 (2026-04-16) for linting, or accept that typed lint rules do not support TS 7 yet. eslint 10 engines: node `^20.19.0 || ^22.13.0 || >=24`, satisfied by Node 26.


## Licence and maintenance red flags summary
- nucleo / nucleo-matcher: MPL-2.0 (needs explicit exception for an MIT project) and no release since 2024.
- fuzzy-matcher: repo archived. sublime_fuzzy: no changes since 2020, non-standard licence on crates.io.
- cocoa: deprecated by its own maintainers in favour of objc2. accessibility (eiz): depends on deprecated cocoa and old `objc` 0.2, no AXObserver.
- objc2 family: single dominant maintainer; framework crates last released October 2025 although the repo is active daily.
- objc2-application-services: all AX functions are `unsafe fn`; AX string constants absent; AXObserver needs feature `libc`.
- typify, quicktype, swift-openapi-generator, insta: Apache-2.0 (tools or dev-only; fine, but list them).
- quicktype: loses `oneOf` tagged unions and strictness; Swift `--just-types` emits wrong enum raw values.
- typescript-eslint: does not yet support TypeScript 7; pin TS 6.0.x.
- std `UnixStream::peer_cred`: still unstable in Rust 1.100.1.
- cargo-fuzz: nightly only.
- tokio-util `FramedRead` ends the stream after `MaxLineLengthExceeded`.
