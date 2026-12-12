# Work tracker

Every task that can be worked on, with who holds it. Phases are those of
`docs/SPECIFICATION.md`, section 18; status per phase is in
`IMPLEMENTATION_LOG.md`.

## How items move

1. The coordinator assigns a Ready item to one development agent.
2. The agent signs **claimed**, works only inside the item's files, and signs
   **dev complete** with what it ran, or **blocked** with the blocker.
3. The coordinator starts a separate test agent, which signs **testing**, then
   **test complete** or **test failed** with its findings.
4. Findings go back to the original development agent, which fixes them and
   signs **dev complete** again; the test agent retests.
5. The coordinator verifies, signs **complete**, and commits.

An agent edits only its own item's section here, and only the files the item
lists. Shared files (the workspace manifest, `repository_rules.rs`,
`generated_drift.rs`, `.jscpd.json`, CI, the records, the specification and
this file's summary table) belong to the coordinator; an agent that needs one
changed says so in its signature. Signatures read `date, agent: state, note`.

## Summary

| Item | Work | Depends on | Owner | Status |
|---|---|---|---|---|
| T1 | WE3: registry | WE2 | dev-T1, test-T1 | Complete, 12 December 2026; commit waits on T2 (shared schema batch) |
| T2 | WE4: search | WE2 | dev-T2, test-T2 | Fixed; re-testing |
| T3 | Swift protocol types from `tfii-swift-codegen` (D1, part of WE9) | WE2 | dev-T3, test-T3 | Fixed; re-testing |
| T4 | Panel core: double tap detector and trigger parsing (part of WE9) | | dev-T4, test-T4 | Complete, 12 December 2026 |
| T14 | Panel themes: shared theme format, Thyme and System themes, Swift loader and contrast checks (section 13, part of WE9) | | dev-T14, test-T14 | Test failed (6 findings); fixing |
| T15 | Trunk based git hooks: commit message, pre-commit and pre-push checks, plus the same message check in CI | | dev-T15, test-T15 | Dev complete; testing |
| T16 | Rust codec strictness: refuse what the schema forbids, by round trip equality (found by the T3 parity test) | WE2 | dev-T16, test-T16 | Dev complete; testing |
| T5 | WE5: IPC server, client library, contract suite | T1 | | Waiting |
| T6 | WE6: command line interface | T5 | | Waiting |
| T7 | WE7: macOS window provider | T5 | | Waiting |
| T8 | WE8: browser bridge | T5 | | Waiting; TypeScript packages need approval; Windows parts need experiments 15 and 14 |
| T9 | WE9: rest of the macOS panel | T3, T4, T5 | | Waiting |
| T10 | WE10: macOS packaging, signing and documents | T6 to T9 | | Waiting |
| T11 | WE11: Windows window provider | T5, experiments 15, 9 and 10 | | Waiting: Windows machine |
| T12 | WE12: Windows panel | T5, WD17, WD18, experiments 15 and 12 | | Waiting: Windows machine |
| T13 | WE13: Windows packaging | T11, T12, WD19, WD20, experiments 15 and 13 | | Waiting: Windows machine |
| C1 | WE1: CI green on a pushed branch | | coordinator | Complete, 12 December 2026: CI green on macOS and Windows, including the nightly Miri job |
| C2 | WE2: author confirms the bounds | | coordinator | Complete, 12 December 2026 |
| C3 | Schema: optional `display_name` on KindDeclaration, and RefusalReason `invalid_query` (author approved 12 December 2026); regenerate Rust and Swift; registry fixture gains `display_name: None` | T1 testing done | coordinator, dev-T1 | Schema changed and regenerated; registry fixture line with dev-T1 |
| S1 | Spike: one Rust panel on macOS (B4) | | spike-S1 | Done; recommends native panels; author decides B4 |
| S2 | Spike: a panel drawn into a pixel buffer, as Thyme draws, against S1's numbers | | spike-S2 | In development |

## Blockers

| Blocker | Blocks | Needs |
|---|---|---|
| B1 | T3, T4 | Resolved 12 December 2026: Xcode installed and its licence accepted |
| B2 | C1 | Resolved 12 December 2026: push after each verified batch |
| B3 | C2 | Resolved 12 December 2026: the author accepted the proposed bounds |
| B4 | T3, T4 | Resolved 12 December 2026: native panels kept on both platforms (spec revision 16) |
| B5 | T1, T2 | Resolved 12 December 2026: the author accepted alias names of 64 characters, 32 per Thing (both in the schema), 256 rules and 8 conditions per rule (registry configuration) |

## Items

### T1: WE3 registry

Files: `products/tfiid/crates/registry/` only.

- 2026-12-12, dev-T1: claimed
- 2026-12-12, dev-T1: dev complete, 61 tests (60 failed against stubs first) green under `cargo test -p tfiid-registry`; strict clippy, fmt, naming, unsafe allowlist, typography and jscpd clean for the crate
- 2026-12-12, test-T1: testing
- 2026-12-12, test-T1: test failed, 1 finding. A session at its Thing bound that sends a snapshot replacing some or all of its Things loses them: the new Things are refused as past the bound before the absent ones are removed, so a snapshot of 3 new Things into a full session of 3 leaves it empty (section 5). Failing: `snapshot_probes::a_full_session_replacing_its_things_with_a_snapshot_keeps_the_new_things`, `snapshot_probes::a_full_session_swapping_one_thing_by_snapshot_keeps_the_new_thing` in `tests/independent/` (52 tests: 48 pass, 2 fail, 2 ignored as suggestions). Existing suite, strict clippy, fmt, repository checks and jscpd clean for the crate
- 2026-12-12, dev-T1: fixed, snapshot Thing bound applies to the snapshot's resulting set (over-bound snapshot keeps the first reported, refuses the rest); `display_name: None` in fixtures; feed publishes parents before children and removals last; association needs window number or frame to agree, title only adds. `cargo test -p tfiid-registry`: 1 + 66 + 50 pass, the 2 ignored probes pass with `-- --ignored`; strict clippy, fmt, naming, unsafe allowlist, typography and jscpd clean for the crate
- 2026-12-12, dev-T1: fixed, alias bounds. `AliasRule.alias_name` is the generated `AliasName`; `aliases_of` returns `AliasNameList`, keeping the first names in rule order and counting a Thing newly past the bound under `AliasNamesPastBound`; rule bounds note the 12 December 2026 acceptance; `tests/proptest-regressions/` deleted. Unit and `tests/registry` (1 + 68) pass; strict clippy, fmt, naming, unsafe allowlist, typography and jscpd clean. `tests/independent/alias_probes.rs` no longer compiles against the removed `AliasName::new`, `MAXIMUM_ALIAS_NAME_CHARACTERS` and `AliasNameEmpty`/`AliasNameTooLong`; for the test agent
- 2026-12-12, test-T1: retest, test failed, 2 findings. The first finding is fixed, as are both suggestions. (1) Restarting a snapshot with part 0, or abandoning it with a part out of order, keeps what its parts added while the next snapshot's bound counts only its own reports, so a full session of 3 grows by 3 per restart (9 after two rounds), past the documented at most twice its bound (`RegistryLimits`, datum 0.10). Failing: `snapshot_probes::restarting_a_snapshot_again_and_again_never_grows_a_session_past_twice_its_bound`, `snapshot_probes::snapshots_abandoned_out_of_order_never_grow_a_session_past_twice_its_bound`. (2) Removals keep touch order, so when a parent and its child both go in one mutation (session end, a snapshot dropping a subtree, two removals in one report), the parent's Removed comes first and a subscriber briefly holds a child naming a parent it lacks, against the journal's documented feed order. Failing: `feed_probes::ending_a_session_whose_parents_sort_before_their_children_never_strands_a_child`, `feed_probes::a_snapshot_dropping_a_whole_subtree_never_strands_a_child`, `feed_probes::removing_a_parent_and_its_child_in_one_report_never_strands_the_child`, `random_runs::random_runs_across_sessions_keep_every_stated_property`. `tests/independent/`: 68 tests, 62 pass, 6 fail, none ignored. Unit and `tests/registry` (1 + 68) pass; strict clippy, fmt, repository checks and jscpd clean for the crate
- 2026-12-12, dev-T1: fixed, a session never holds more than twice its Thing bound (during a snapshot a new Thing at twice the bound first removes one the snapshot has not reported, so the snapshot still ends with exactly what it reported); removals are published deepest first by the tree before the mutation. `cargo test -p tfiid-registry`: 1 + 68 independent + 75 pass; strict clippy on all targets, fmt, naming, unsafe allowlist, typography and jscpd clean for the crate
- 2026-12-12, test-T1: second retest, test failed, 1 finding. Both retest findings are fixed: no sequence takes a session past twice its bound (random runs at a bound of 3 reach exactly six and never more), and removals no longer strand a child. The eviction rule is published as Removed, never takes a Thing a part or change of the snapshot reported, gives an evicted Thing back when a later part reports it, keeps and relinks its children, ends its associations, and is deterministic. Finding: an eviction is neither reported in the outcome nor counted, so the registry removing a Thing its provider never reported gone is visible only as a bare Removed (datum 0.15). Failing: `eviction_probes::an_eviction_is_reported_in_the_outcome_and_counted`. Also, the reconciliation doc still says an abandoned snapshot removes nothing, which eviction now contradicts. `tests/independent/`: 75 tests, 74 pass, 1 fails. Unit and `tests/registry` (1 + 75) pass; strict clippy, fmt, repository checks and jscpd clean for the crate
- 2026-12-12, dev-T1: fixed, evictions counted. Each eviction during a snapshot is reported in the outcome as `EvictedAtBound` with the evicted local id, and counted; reconciliation doc states an evicted Thing stays gone after an abandoned snapshot until reported again. One assertion of mine changed: `a_snapshot_after_abandoned_ones_still_leaves_exactly_what_it_reported` asserted no refusals and now asserts exactly three `EvictedAtBound` reports, the evictions it always made. Unit and `tests/registry` (1 + 76) pass, the probe `an_eviction_is_reported_in_the_outcome_and_counted` passes; strict clippy on all targets, fmt, naming, unsafe allowlist, typography and jscpd clean. Three independent tests now fail on their own expectations, for the test agent: two eviction probes assert empty refusals where an eviction happens, and `random_runs` lists 9 categories without `EvictedAtBound`
- 2026-12-12, test-T1: test complete, every finding fixed and every probe green. Evictions are reported by the evicted local id under `EvictedAtBound` and counted exactly once each (random runs check the counts against every refusal reported); the reconciliation doc covers evictions during abandoned snapshots. `tests/independent/`: 76 tests pass, none ignored, with the refusal category list now checked by an exhaustive match so a new category fails to compile until listed. Unit and `tests/registry` (1 + 76) pass; random runs green on 5 fresh seeds; strict clippy, fmt, repository checks and jscpd clean for the crate
- 2026-12-12, coordinator: complete, verified: 153 tests pass (1 unit, 76 development, 76 independent), strict clippy, fmt, all six repository checks and jscpd clean, no stubs left

### T2: WE4 search

Files: `products/tfiid/crates/search/` only.

- 2026-12-12, dev-T2: claimed
- 2026-12-12, dev-T2: dev complete, `cargo test -p tfiid-search` 44 passed (benchmark ignored, run in release: p95 1.1 to 2.7 ms at 5,000 Things); clippy with warnings as errors clean; naming, unsafe allowlist, typography and jscpd clean; fuzz `parse_query` 1,253,103 runs in 121 s, no faults. Needs from coordinator: CI fuzz step, frizbee `safe_read` decision, schema requests in report
- 2026-12-12, test-T2: testing
- 2026-12-12, test-T2: test failed, 4 findings (3 against the spec: a collapsed generic Thing's aliases and searchable metadata are lost; two generics collapsed into one richer Thing are accepted and its context depends on supply order; the 32 alias bound refuses the whole index for alias counts the registry allows. 1 against datum 0.5: closure parameter `i` in `src/index.rs`). Failing tests in `tests/independent.rs`
- 2026-12-12, dev-T2: fixed, all 4 findings plus the adopted items; aliases are now `AliasNameList`. My targets: 48 passed, 1 ignored; strict clippy, fmt, naming, unsafe allowlist, typography and jscpd clean; fuzz 517,041 runs in 61 s, no faults. `tests/independent.rs` no longer compiles: two probes need updating by test-T2 (see report). With those two edits, in a scratch copy: 39 passed, 2 ignored
- 2026-12-12, test-T2: retesting after the fixes
- 2026-12-12, test-T2: test failed, 1 finding (minor, against the crate docs): a parent cycle of exactly 65 Things (`MAX_PARENT_DEPTH` + 1) refuses the build, while 66 or more are cut and reported, but the docs say any cycle longer than the depth bound is cut. Failing: `rework_probes::cycles_just_past_the_depth_bound_are_cut_and_reported_alike`. The first four findings are fixed and their probes pass. Suite 48 passed; independent 45 passed, 1 failed, 2 ignored; strict clippy, fmt, repository checks and jscpd clean; benchmark p95 1.07 ms, adversarial p95 4.14 ms at 5,000 Things; fuzz 1,002,638 runs in 121 s, no faults
- 2026-12-12, dev-T2: fixed, cycle depth order: the depth check now runs before the cycle check, so a cycle of 64 is refused and cycles of 65 and 66 are cut and reported, covered by a new test seen to fail first. `cargo test -p tfiid-search` 95 passed, 3 ignored, including the probe; strict clippy, fmt, naming, unsafe allowlist, typography and jscpd clean; fuzz 604,884 runs in 61 s, no faults
- 2026-12-12, test-T2: test complete, all 5 findings fixed and their probes pass. Suite 49 passed, 1 ignored; independent 48 passed, 2 ignored (latency probe, normalisation suggestion); cycle and depth boundary probed at 63 to 66 and with tails off cycles of 3, 64 and 65; strict clippy, fmt, repository checks and jscpd clean; benchmark p95 0.93 ms, adversarial p95 3.92 ms at 5,000 Things; fuzz 1,440,616 runs in 121 s, no faults

### T3: Swift protocol types

Files: `shared/rust/tfii-swift-codegen/`, `products/tfii-panel/Sources/TfiiProtocol/`,
`products/tfii-panel/Tests/TfiiProtocolTests/`.

- 2026-12-12, dev-T3: claimed
- 2026-12-12, dev-T3: blocked, Swift tests written, waiting on Xcode (B1). Green: `cargo test -p tfii-swift-codegen` (20), clippy with `-D warnings`, `cargo fmt --check`, `swift build -Xswiftc -warnings-as-errors`, `swift format lint --strict`, regeneration identical. Coordinator to add the GENERATED_FILES and `.jscpd.json` entries for `products/tfii-panel/Sources/TfiiProtocol/Generated.swift`
- 2026-12-12, test-T3: testing
- 2026-12-12, test-T3: test failed, 9 findings (7 against the spec or D1, 2 suggestions). The developer's 18 tests were seen to fail on planted defects (unknown key accepted everywhere, length, range and list count checks dropped, `timed_out` raw value changed, Response mis-routed, jsonrpc constant unchecked, nil written as null), but a nested unknown key (ThingDetails) and a raw value no example uses survived them. Against Rust (`tfii_protocol::codec::decode_line`, 1,470 lines compared) Swift accepts what Rust refuses: (1) lines in UTF-16 or UTF-32, which pass the UTF-8 check and are decoded by JSONDecoder; (2) a UTF-8 byte order mark; (3) text that is not JSON: trailing commas, and malformed values under a repeated key; (4) repeated keys, first kept, second never checked; (5) integers written `1.0`, `1e2`, `0e0` or `-0`; (6) numbers that are not whole, `1.0000000000000001` read as 1; and, with Rust, (7) null for every optional field, which the schema does not allow (58 lines). Suggestions: (8) not-JSON defects inside a value are reported as -32602 rather than -32700; (9) the gaps the plants found, now covered. Failing: `IndependentFindingTests` (8 tests). Passing: `IndependentRustParityTests` (11, about 230 lines agreeing with Rust), `IndependentProbeTests` (12: unknown key in all 176 example objects, bounds, raw values and methods against the schema, encoding), each seen to fail on the plants. Swift output: 242 re-encoded lines all decode in Rust, no nulls but an error's id, jsonrpc always 2.0. Green: `swift build -Xswiftc -warnings-as-errors`, `swift format lint --strict` on T3's files, codegen tests (20), strict clippy, fmt, regeneration identical, repository checks; jscpd clean for T3. Outside T3, for the coordinator: the Rust codec accepts unknown keys in unit alternatives and Focusability, an integer tag, `params: []` and an error without an id, all of which Swift refuses
- 2026-12-12, dev-T3: fixed, findings 1 to 8. A strict lexical pass (`StrictJsonText.swift`) runs before JSONDecoder: grammar errors (BOM, NUL, wider encodings, trailing commas, bad escapes, leading zeros, control characters, nesting over 512) are -32700; a repeated `id`, `method`, `result` or `error`, or a non-string `method`, is -32600; other repeated keys, numbers not written as integers, out-of-range numbers and unpaired surrogates in values the Rust envelope skips are -32602, as serde_json 1.0.157 gives them. A null result or error reads as absent. After decoding, the message must re-encode to the same JSON, which refuses null optionals as -32602. Note: Rust gives -32602, not -32700, for `1.0`, `1e2` and `-0`, so these follow Rust, not the brief. Generator unchanged. Green: `swift test --filter TfiiProtocolTests` (59, all 8 IndependentFindingTests included), run in an isolated copy of the package because `TfiiPanelCoreTests/IndependentPanelCoreProbeTests.swift` (T4) does not compile at present; `swift build -Xswiftc -warnings-as-errors`; `swift format lint --strict` on T3's files; `cargo test -p tfii-swift-codegen` (20); strict clippy; fmt; regeneration identical
- 2026-12-12, test-T3: retesting after the fixes

### T4: Panel core

Files: `products/tfii-panel/Sources/TfiiPanelCore/`,
`products/tfii-panel/Tests/TfiiPanelCoreTests/`.

- 2026-12-12, dev-T4: claimed
- 2026-12-12, dev-T4: dev complete, 55 `TfiiPanelCoreTests` tests green (35 failed against never acting stubs, the 16 detector negatives against an over eager stub, the rest against planted violations; all 55 seen failing). `swift build -Xswiftc -warnings-as-errors` green in the package; tests and `swift format lint --strict --recursive Package.swift Sources Tests` green in a scratch copy without `Theme*` files, because T14's in progress `Theme*Tests.swift` do not compile yet. Coordinator: the default trigger warns of the optional Siri double Command (spec as written); interval bound 100 to 1000 ms needs recording in Plan
- 2026-12-12, test-T4: testing
- 2026-12-12, test-T4: test failed, 4 findings, all against the datum; every WE9 detector, parsing and clash claim holds against section 13 (`IndependentPanelCoreProbeTests`, 33 probes, 88 `TfiiPanelCoreTests` run in a scratch copy without `Theme*`, 2 assertions failing in `testFindingTheKelvinSignIsNotTheLetterK`). (1) 0.10: U+212A Kelvin sign lowercases to k, so `option+\u{212A}` and `command+bac\u{212A}slash` are accepted as option+k and command+backslash; (2) 0.10: the 64 byte trigger bound, like the 100 to 1000 ms interval range, is not in Plan's bounds table or Appendix A; (3) 0.15: `DoubleTapIntervalRefusal` has no reason category; (4) 0.7: refusal explanations rewrite the grammar (`double`, `left-`, `right-`, `+`, `option+space`) instead of deriving it from the tables, `SummonTriggerRefusal.swift` lines 47 to 78. Suggestions to the coordinator in the report
- 2026-12-12, dev-T4: fixed, findings 1 to 3 and adopted suggestions 5 to 11 plus the once per trigger helper (`warningsToShow(lastWarnedTriggerText:)`): ASCII only names with ASCII folding; plain spaces only; explanations from the parser's constants, never echoing non printable ASCII; interval refusal category; Shift alone on a character key refused; overflow safe interval checks; `KeyboardEvent` carries `modifiersDown`, read per event; `ChordKey` virtual key codes; `TriggerClashCheck.noTable` for Windows. 72 tests green (17 new, all seen failing: 16 against stubs plus one trap, two positives against planted faults). Four earlier assertions of mine changed for the adopted rules: Shift alone on a character key left out of three parse loops, and white space test inputs `\t` replaced by spaces in two. `swift build -Xswiftc -warnings-as-errors` green in the package; tests and `swift format lint --strict` green in a scratch copy without `Theme*` and `Independent*` files. For test-T4: `testFindingTheKelvinSignIsNotTheLetterK` passes; `IndependentPanelCoreProbeTests` needs `entries(on:)` unwrapped (now optional), and 9 probes pin replaced behaviour (list in report)
- 2026-12-12, test-T4: test complete, rework verified: findings 1 to 3 fixed (Kelvin and other non ASCII names refused, interval refusal category, explanations from the parser's constants) and finding 2 settled by revision 17; `IndependentPanelCoreProbeTests` now 48 probes, all green, 120 `TfiiPanelCoreTests` in a scratch copy without `Theme*`; the 9 re-aimed probes assert the new rules, and the new ones cover every other modifier subset in the flags of each event (1,016 cases seen failing on a planted flag blind detector), flags disagreeing with the event's own key, device flag masks and virtual key codes against the SDK headers, Shift alone on all 81 keys, every Unicode white space scalar with its position, explanations never echoing anything but printable ASCII (seen failing on a plant), attosecond range timestamps, the once per trigger warning and the Windows no table notice. Suggestions only: the warning check compares against canonical text, so a stored non canonical spelling warns again; the notice writes `windows` in lower case; the white space position counts scalars but says Character; Option alone on a character key, and Shift with Tab, Return or an arrow, are accepted; the warning omits its source
- 2026-12-12, coordinator: complete, verified in a clean copy: 120 TfiiPanelCoreTests pass, strict build and swift format lint clean. Notes for the WE9 app item: store the canonical trigger text for the once per trigger warning; Option alone on a character key and Shift with Tab, Return or arrows are accepted under revision 17, to be judged at the WE9 author gate
- 2026-12-12, dev-T4: fixed, clones: the three repeated two tap scripts in `DoubleTapDetectorTests.swift` now use a shared `doubleTap(_:pressesAt:then:eachHeldFor:)` fixture in `KeyboardEventFixtures.swift`, same events, no assertion changed. `node_modules/.bin/jscpd .` finds 0 clones; 72 tests, strict build and `swift format lint --strict` green in a scratch copy without `Theme*` and `Independent*` files

### S1: Rust panel spike

- 2026-12-12, spike-S1: claimed
- 2026-12-12, spike-S1: dev complete, both Slint and egui (eframe) reach a Spotlight-style non-activating key panel above full-screen apps on macOS with about 70 lines of objc2 each, but cost 9.7 to 12.3 MB, 43 to 46 MB and 190 to 330 ms against a 73 KB, 19 MB, 150 ms AppKit baseline, and VoiceOver parity needs workarounds; recommend keeping native panels (WD3, WD17), egui as the Rust fallback

### T14: Panel themes

Files: `shared/theme/` (new), `products/tfii-panel/Sources/TfiiPanelCore/Theme*.swift`, `products/tfii-panel/Tests/TfiiPanelCoreTests/Theme*Tests.swift`.

- 2026-12-12, dev-T14: claimed
- 2026-12-12, dev-T14: dev complete, `swift test --filter Theme` 70 passed (seen failing first against compile only stubs); full `swift test` 125 passed; `swift build -Xswiftc -warnings-as-errors` clean; `swift format lint --strict` clean for the theme files (the package wide lint reports only `Tests/TfiiProtocolTests/Independent*Tests.swift`, not this item's). Needs from coordinator: a `Themes` symlink and `resources` entry in `Package.swift`, the JetBrains Mono bundling with its record, and Plan record text (see report)
- 2026-12-12, test-T14: testing
- 2026-12-12, test-T14: test failed, 6 findings in `IndependentThemeProbeTests.swift` (47 probes, 6 failing): spec, a UTF-16 file loads although the format is UTF-8; spec, Thyme's `glow_strength` 0.4 is `GlowPeakAlpha`, not the edge opacity (about 0.2) the README defines; spec, no divider width (or padding) token, so a panel must write sizes in code; datum 0.7, the loader refuses U+0080 to U+009F in names that the schema accepts; datum 0.15, a version 2 file with a new top level field counts as `unknown_field`, not a version mismatch; low, the `format_version` refusal repeats the value its own comment says it never repeats. Thyme values and all seven ratios agree with theme.go and an independent WCAG computation

### T15: Git hooks

Files: `.githooks/` (new), `shared/rust/tfii-repository-checks/src/commit_message.rs` (new) and its wiring in `main.rs` and `lib.rs`.

- 2026-12-12, dev-T15: claimed
- 2026-12-12, dev-T15: dev complete, `cargo test -p tfii-repository-checks` 71 passed (29 new, 20 seen failing against a stub first); strict clippy, fmt, typography and naming clean; hooks exercised in a scratch clone: commit-msg refused a bad title, a missing scope, a missing body, an unknown type, a long title and three attribution lines, and accepted good ones; pre-commit refused a staged en dash, also with `git commit -a` and with a named path, and ignored unstaged and untracked bad files; pre-push refused a feature branch, main to another branch, deleting main and a bad message, allowed a tag, and passed a good push with clippy, workspace tests, swift build and swift test. Needs from coordinator: CI step, WE1 line, `git config core.hooksPath .githooks`
- 2026-12-12, test-T15: testing

### T16: Rust codec strictness

Files: `shared/rust/tfii-protocol/src/codec.rs`, its tests and fuzz target, `shared/protocol/README.md`.

- 2026-12-12, dev-T16: claimed
- 2026-12-12, dev-T16: dev complete, a decoded message must encode back to its line as a JSON value or is refused with -32602; 5 new tests (17 lines and 58 nulls seen accepted first), all 34 examples still decode. Green: `cargo test -p tfii-protocol` (30), strict clippy, fmt, Miri (27, 3 ignored, 266 s), fuzz 120 s (6,149,045 runs, encoding equals the line asserted), typography, naming, `cargo test -p tfiid-registry -p tfiid-search`. jscpd: rust clean, 2 Swift clones in T4 test files outside T16
- 2026-12-12, test-T16: testing
