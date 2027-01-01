# Actual contract evaluation

The Plan stage record that every product shares, with the experiments, the
dependencies and the reference implementations read, is
[shared/docs/evaluation/ACTUAL_CONTRACT_EVALUATION.md](../../shared/docs/evaluation/ACTUAL_CONTRACT_EVALUATION.md).
Each product's own is in its `docs/evaluation` folder.

## The move to version 3.1 of the engineering datum

Read in full on 1 January 2027, at commit `4e84889` of the datum's repository,
and compared with version 2 at `330036b`. Every rule was held against the
repository, not only those that changed.

| Rule | Found | Now |
|---|---|---|
| The specification is the contract | Installing with Homebrew and the release certificate were in no specification; two libraries were named in section 13 without a reason | Specification revision 57 |
| 0.1, git writes, trunk, worktrees, commit messages | Worked so already; deviation DV2 covered the old ban | DV2 closed |
| 0.1, hooks tested in throwaway repositories | Only their installer was; the rules had been tried by hand | `.githooks/tests/test-hooks.sh`, with 12 planted faults, each caught |
| Stage three, every push and pull request | Miri and the fuzz targets ran once a night, and a waiting run on `main` was dropped for a newer one | Both run in `ci.yml`, and every push has a run of its own |
| Part 2, documents always required | The Windows panel lacked three, every product a specification, and the root two | Written; the `required-documents` check refuses a missing one |

Miri over the codec and the query grammar was run as Linux, on macOS with
`nightly-2026-12-09`, before its jobs moved there. The fuzz targets cannot be
run so, and run on Linux first in CI.
