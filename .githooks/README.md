# Git hooks

Trunk based hooks for this repository (T15). Every commit goes straight to
`main` in small batches, so these hooks hold each commit and each push to the
checks continuous integration applies.

## Installing

From the repository root, once per clone:

```sh
sh .githooks/install.sh
```

It writes three small files in git's own hooks folder, `.git/hooks`, which no
commit can change. Each runs the tracked hook of its name here. Do not set
`core.hooksPath` to this folder instead: a branch could then add a hook of
another name, such as `post-checkout`, and have it run by being checked out.
The installer removes that setting, which this repository once asked for.

## Other people's branches

With the hooks installed so, checking out a branch or a pull request runs
nothing of it. Anything after that does: a commit made there, a build, a
test, `pnpm install` or a `mise` task runs that branch's own code as you.
Read a pull request on GitHub before running any of these on it.

The hooks need `cargo`, and Node.js with `pnpm install` run once for `jscpd`,
the generated TypeScript checks and the browser extension's checks.
Where `swift` is installed they also check the panel. A missing tool is named
before any check starts.

## The checks, listed once

`checks.sh` lists every check as a named stage: `format`, `repository`,
`duplicate-code`, `swift-format`, `typescript`, `hook-install`, `clippy`, `leftover-check`,
`rust-tests`, `swift-build`, `swift-tests`, `commit-messages` and
`message-file`, with the groups `commit` and `push`. `rust-tests`,
`swift-tests` and `macos-packaging` run their tests in process groups of
their own, and after each, passed or failed, any process left in those
groups from the target or build folders is named and stopped, and the
stage fails (TESTING.md, "Tests leave nothing behind"); `leftover-check`
runs that check against planted leftovers
(`.githooks/tests/test-leftover-check.sh`). The hooks run its stages, and each continuous integration step runs
one stage with `sh .githooks/checks.sh`, so a check is added or changed in one
place. Every Rust build treats warnings as errors.

## What each hook runs

| Hook | Copy | Stages |
|---|---|---|
| `pre-commit` | the index, through `git checkout-index` | `commit`: `cargo fmt --all --check`, the repository checks `all`, `jscpd`, and `swift format lint --strict` on the panel where `swift` is installed |
| `commit-msg` | the index, to build the checks | `message-file` on the message git is about to record |
| `pre-push` | the pushed tip, read into a temporary index | trunk rules, then `commit-messages` over the commits the remote lacks, then `push`: the `commit` stages, the hooks' installer, strict clippy, the workspace's Rust tests, the browser extension's `typescript` stage, and on macOS `swift build` and `swift test` for the panel |

### What the copy guarantees, and what it does not

Each hook copies exactly what is being committed or pushed into a fresh
temporary directory, runs the copy's own `checks.sh` there, and removes the
copy, with any SwiftPM lock files named after it, on every exit, failure
included. No hook changes a file in the repository.

The files checked are the staged or pushed files and nothing else, so
unfinished files others have left in this checkout cannot pass or fail a
commit. Other things still come from outside the copy: the hook scripts and
`hook-library.sh` run from the working tree, `jscpd` and every other Node.js
package from the working tree's `node_modules`, linked into the copy, and the toolchains and git configuration from the machine.
Hooks can also be skipped with `git commit --no-verify`, which is why
`pre-push` and continuous integration check the commits again.

Hook builds use their own target directory, `target/hooks`, so a build from a
copy never replaces artefacts built from the working tree. One hook at a time
per checkout runs its checks: each takes the lock `target/hooks.lock` before
writing its copy and keeps it until it exits, because cargo judges freshness
by modification times and a copy written before another hook's build could
otherwise be taken as built. A hook waiting for the lock says so, clears a
lock whose owning process has ended, and gives up loudly after 30 minutes
(`TFII_HOOK_LOCK_WAIT_SECONDS` changes the limit). Every cargo stage passes
`--locked`, so a lock file out of step with a manifest fails the check
rather than being rewritten.

### Trunk rules

`pre-push` refuses, before building anything:

- a push to any branch other than `main`;
- deleting `main`;
- a push of `main` when the remote's `main` is not known locally (fetch
  first) or would not fast forward (rebase on it rather than overwrite it);
- a tag that marks a commit neither on the remote's `main` nor in the push of
  `main` being made. When the push goes to a URL with no tracking ref, the
  remote's `main` is asked for with `git ls-remote`.

`pre-push` also checks for its tools before it copies anything.

Deleting another branch or a tag is allowed.

## Commit message rules

The `commit-message` check in `shared/rust/tfii-repository-checks` holds these
rules; the hooks and continuous integration only call it.

- The title is `type(scope): summary`, or `type(scope)!: summary` for a
  breaking change.
- The type is one of `feat`, `fix`, `docs`, `test`, `build`, `ci`, `chore`
  and `refactor`.
- The scope is required: one word of lower case letters, digits and hyphens,
  starting with a letter, such as `search`, `we2` or `tfii-panel`.
- One space follows the colon, then the summary.
- The title holds at most 72 characters.
- A blank line follows the title, then a body of a few lines saying what
  changed, with at least one letter or digit. The body is required.
- No attribution line. With look alike hyphens read as hyphens, and leading
  punctuation such as a list marker or `#` skipped:
  - **Co-author keys.** A line whose first word starts `co-author` or
    `coauthor` (`Co-Authored-By`, `Co-author`, `Co-authored`) is refused, with
    or without a colon, whatever follows.
  - **Attribution trailers.** A trailer is read as git reads one, even with
    spaces before the colon. A key made of `assisted`, `generated`, `made`,
    `written`, `created`, `authored`, `built`, `powered`, `produced`, `helped`,
    `suggested` or `developed`, optionally after `co-`, joined
    by a hyphen to `by`, `with` or `using`, or the key `With-help-from`, is
    refused only when its value names an assistant: `Helped-by: Copilot` is
    refused, while `Generated-by: schema generator v2` and
    `Helped-by: Devin Smith` pass. In such a value an ambiguous name counts
    in any case, since a lower case name there cannot be a person's, so
    `Assisted-by: claude` and `Co-developed-with: claude` are refused. A key starting `AI-`, such as `AI-Assisted: yes`, is
    refused whatever its value.
  - **Person trailers.** Every other trailer, such as `Signed-off-by`,
    `Reviewed-by`, `Reported-by`, `Tested-by` or `Acked-by`, is judged only by
    the address rule below, so `Reviewed-by: Devin Smith` passes.
  - **Prose.** A line is refused where an attribution verb (one of the verbs
    above) is followed by `by`, `with` or `using`, then optionally any of
    `the`, `help`, `of`, `from`, `a` and `an`, then an assistant's name, as in
    `This commit was generated by Claude.` or `Written with the help of
    ChatGPT`. A line containing `AI assistant`, `AI generated`,
    `AI-generated`, `AI-assisted`, `LLM-generated` or `LLM-assisted`, in any
    case, is refused too.
  - **Anywhere.** A robot emoji, or an assistant vendor's no reply address
    (`noreply@anthropic.com`, `noreply@openai.com`), is refused anywhere.

  Assistant names come in two lists:
  - **Unambiguous**, matched as whole words in any case: Anthropic, ChatGPT,
    OpenAI, Copilot, Codex, Gemini, Llama, Grok, Mistral, DeepSeek, Qwen,
    Windsurf and Aider; `GPT` followed by a digit or a hyphen, such as
    `GPT-5` or `gpt4o`; `Claude Code`; and LLM, `language model` and
    `large language model`, so `Generated by an LLM` is refused.
  - **Ambiguous**, because each is also an ordinary word or a person's name:
    Claude, Cursor, Opus, Sonnet, Haiku, Bard, Devin and AI. In prose each
    counts only written exactly so (AI in capitals), and anywhere only when
    followed by the end of the line,
    punctuation, a version number, or one of `Code`, `Desktop`, `assistant`,
    `model` and `agent`. So `Built with cursor handling`, `Built with AI
    ranking off`, `Written by Opus Fixture tests` and `Made by Haiku OS users`
    pass, while `Made with Cursor Desktop` and `Built with Claude 3` do not.

The commit-msg hook checks a draft: lines starting with git's comment prefix
(`core.commentChar`, `#` by default) and everything from git's exact scissors
line on are ignored, as git strips them. A recorded commit, as `pre-push` and
continuous integration read it, is checked word for word, since `git commit -m`
and `git commit -F` keep such lines.

Titles in the exact forms git writes are spared the title and body rules, so
no git operation is blocked. Once recorded, a `Merge` title must sit on a
commit with two or more parents, and a `Revert` or `Reapply` title must keep
git's `This reverts commit ID.` body line. The forms: `Merge branch '...'` (and `branches`,
`remote-tracking branch`, `tag` and `commit`, optionally with ` of SOURCE` and
` into BRANCH`), `Merge pull request #N from SOURCE`, and `Revert "..."` or
`Reapply "..."` with the quotation ending the title. Titles starting
`fixup! `, `squash! ` or `amend! ` pass the commit-msg hook so
`git commit --fixup` works locally, but `pre-push` and continuous integration
refuse them: squash them with `git rebase --autosquash` first. The attribution
rule applies to every message.

### History baseline

`history-baseline` holds the commit where checked history begins. Commits up
to and including it predate these rules and are exempt; every later commit is
checked. Continuous integration checks the commits after the baseline up to
the pushed tip, and `pre-push` does the same when the remote has no `main`.
The `commit-messages` stage refuses a missing or blank baseline, a base or
tip that is not a commit, a base that is not an ancestor of the tip, and
extra arguments.

To check by hand, from the repository root:

```sh
sh .githooks/checks.sh commit-messages
```
