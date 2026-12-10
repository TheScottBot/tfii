# Implementation deviations: shared

Every departure from a contract, from the project specification
(`docs/SPECIFICATION.md`), or from the engineering datum (version 2, 20 September
2026) that concerns what `shared/` holds or every product at once. Each entry
gives the rule, what is done instead, the reason, the author's decision and the
covering test. Each product directory keeps its own file for its own departures.

## DV1: duplicate code detection within each language, not across them

Recorded 10 December 2026.

**Rule departed from:** specification WE1, Work: "a cross language duplicate
code detector".

**What is done instead:**

- `jscpd` runs over the tree in CI, detecting duplication within each language
  it supports: Rust, Swift and TypeScript.
- Duplication across languages that matters most, the protocol's types and
  bounds written again in a second language, cannot occur unnoticed: every type
  that crosses a process boundary is generated from `shared/protocol`, and the
  generated type drift check fails on any hand edit (specification section 3).

**Reason:** no tool found detects the same logic written in two languages
(Plan finding WF10; `shared/docs/evaluation/ACTUAL_CONTRACT_EVALUATION.md`,
section 7). `jscpd` 5.4.3 documents cross format grouping only for JavaScript
and TypeScript.

**Author's decision:** decision D3, accepted on 10 December 2026 with the words
"Accept recommendations".

**Covering test:** the WE1 planted violations for this check: a duplicated block
within one language, which `jscpd` must fail on, and a hand edit to a generated
type, which the drift check must fail on.

**Note of 10 December 2026, WE1:** the planted Rust and Swift clones were
reported and `jscpd` exited 1 (shared Plan record, section 10). Version 5.4.3
also offers an experimental `--semantic` mode across languages, not adopted;
the reasons are in the same section.
