# Testing

Every check is a named stage of `.githooks/checks.sh`, the one list the git
hooks and continuous integration both run, from the repository root:

```sh
sh .githooks/checks.sh STAGE
```

Every Rust build treats warnings as errors and uses the lock file as
recorded. Each product's TESTING.md names its own suites.

| Stage | What it runs | Where it runs |
|---|---|---|
| `format` | `cargo fmt`, checking only | pre-commit; CI `rust` on macOS and Windows |
| `repository` | the tree wide checks: typography and spelling, naming, the unsafe allowlist, dependency direction, generated file drift, duplicate files, required documents | pre-commit; CI `repository-checks` |
| `duplicate-code` | `jscpd` within each language | pre-commit; CI `duplicate-code` |
| `swift-format` | `swift format lint`, strict, on the panel | pre-commit where Swift is installed; CI `macos-panel` |
| `clippy` | clippy over the workspace | pre-push; CI `rust` |
| `hook-install` | the hooks' installer (`test-install.sh`) and each rule of the three hooks, seen to refuse what breaks it with its own reason (`test-hooks.sh`), in throwaway repositories | pre-push; CI `repository-checks` |
| `leftover-check` | the leftover process check below, against planted leftovers, through the real stages with a stand in for cargo; skipped where the check is | pre-push; CI `rust` on macOS |
| `rust-tests` | every Rust test in the workspace | pre-push; CI `rust` |
| `typescript` | the browser extension: `tsc`, `eslint`, its tests, its build, and its signing script against a stand in for Mozilla | pre-push; CI `typescript` |
| `swift-build`, `swift-tests` | the panel and its tests | pre-push on macOS; CI `macos-panel` |
| `swift-release` | the panel's release build links only the release Rust library | pre-push on macOS; CI `macos-release`, as part of that stage |
| `csharp-tests` | the Windows panel's C# compiled, and its portable core's tests | pre-push where the .NET SDK is installed; CI `windows-panel` by its own steps |
| `macos-packaging` | the packaging scripts: assemble and sign ad hoc, install into and uninstall from temporary home folders with a stand in for launchctl, the Homebrew package made, installed and removed with a stand in for Homebrew, and the edge cases probed in testing (`probe-packaging-t10.sh`) | pre-push on macOS; CI `macos-packaging` |
| `macos-release` | the whole macOS release built and signed ad hoc | CI `macos-release` |
| `start-release.sh` | each program of that release starts and answers, on macOS 15 and 26 | CI `older-macos`, which also runs the panel's tests as `macos-panel` built them on both, and `rust-tests` and `macos-packaging` on 15 (T82) |
| `experiment-kit` | the Windows experiment kit | pre-push on Windows; CI `experiment-kit` |
| `commit-messages` | every commit message after the history baseline | CI `repository-checks` |

On every push to `main` and every pull request, CI also runs Miri
(`memory-analysis`) and each fuzz target for a minute (`fuzz`), on Linux and a
pinned nightly toolchain. They are not stages, since no hook runs them.

The nightly workflow, `.github/workflows/nightly.yml`, runs the tests of random
input on other input each night. It also looks up every `Cargo.lock` in the RustSec advisories with `cargo-audit`, and fails for a
crate that is vulnerable, unsound, yanked or marked unmaintained (T55).

## The test pyramid

Most tests are of plain code and take milliseconds; each layer above is
slower, or runs in fewer places, and is kept for what the layers below it
cannot know. Times are of the tests alone, in debug builds, measured on
25 December 2026 on an Apple silicon Mac, those of `tfiid-ipc`, `tfii-cli`
and the macOS window provider a day later (T47).

| Layer | What it is for | Suites | Measured |
|---|---|---|---|
| Pure logic | arithmetic, decisions, formats and drawing into memory: no window or socket; the few that time themselves, and the repository checks' own, which start processes, are here too | Rust: `tfiid-search`, `tfiid-registry`, `tfii-protocol`, `tfii-configuration`, `tfii-displayable-text`, `tfii-drawn-panel`, `tfii-tray-icon`, the code generators and the repository checks. Swift: `TfiiPanelCoreTests`, `TfiiProtocolTests` | `tfiid-search` 119 tests in 0.7 seconds; `TfiiPanelCoreTests` 330 in 22, of which 20 are three exhaustive tests; `PanelGeometryTests` 13 in 0.3 |
| Components against doubles | one component with its neighbours replaced, or two joined by a real socket or process on this machine | Rust: `tfiid-ipc`, `tfiid`, `tfii-client`, `tfii-cli`, `tfii-provider-contract`, both window providers, the native host, the C ABI. Swift: `TfiiPanelModelTests`. C#: `Tfii.PanelCore.Tests`, pure logic included. The browser extension's tests, against a fake browser | `tfiid-ipc` 219 in 3 seconds; the macOS window provider 161 in 2, and up to 40 more for its `main_thread_accessibility`, thousands of passes over the real system that show its memory stays flat; `tfii-cli`, which starts the real executable, 162 in 3; `TfiiPanelModelTests` 265 in 7, of which 5 are one exhaustive test; `Tfii.PanelCore.Tests` 96 in 0.1; the extension's in 0.2 |
| Real platform interface | what only AppKit or Windows can answer: how it rounds, lays out, scrolls, hit tests, draws and reports to VoiceOver | `TfiiPanelInterfaceTests` on macOS; `Tfii.PanelWin32.Tests` on Windows | `TfiiPanelInterfaceTests` 99 in 2 seconds, with a Swift build before it; the Windows tests not measured |
| Performance | what each action costs the processor, as instructions held to a budget, and how much is drawn for it, as counts that need no clock ([the panel's TESTING.md](products/tfii-panel/TESTING.md), Processor budgets) | `PanelCostTests` and `PanelWorkCountTests` in `TfiiPanelInterfaceTests` | 23 in 4 seconds, most of it panels left alone; the budgets are skipped, with the reason, where the machine counts no instructions |
| Packaging and install | what is shipped: assembled, signed, linked, installed and uninstalled | stages `macos-packaging`, `swift-release`, `macos-release`, `experiment-kit` | `macos-packaging` 55 seconds with its executables built; the others not measured |
| The whole app, by hand | the parts together on a real desktop | the author gates below | as long as a person takes |

The whole of `rust-tests` took 1 minute 33 seconds with everything built
(T47), and `swift-tests` 39 seconds, 37 of it the tests (T51).

Slow because they are exhaustive, not because they are at the wrong layer;
leave them out with `--skip` while working on something else:

- `testTheLoaderAgreesWithTheSchemaPatternOnEveryBasicPlaneScalar`, 15
  seconds, and the two `testTheLoaderAndTheSchemaAgreeOnEveryScalar` tests, 3
  seconds each, in `TfiiPanelCoreTests`;
- `testEveryScalarIsRemovedOrJoinedExactlyAsTheIndependentListsSay`, 5
  seconds, in `TfiiPanelModelTests`;
- `variation_sequences`, 6 seconds, in `tfii-displayable-text`, and
  `codec_independent`, 5 seconds, in `tfii-protocol`.

The rules:

- A bug gets a test at the fastest layer able to catch it, and the test is
  shown to fail without the fix.
- Arithmetic and decisions belong in pure code. The interface measures, asks
  and assigns, as `PanelWindowController` does with `PanelGeometry`.
- A test that needs the platform's answer uses awkward values, not ones that
  happen to suit the machine it was written on: a height no screen's pixels
  hold rather than 60.5, which a screen at 200% keeps and one at 100% rounds
  (T34, T37); either line ending; a clock the test sets.
- A test waits for the thing itself: a process ending, a line written, a
  double told, a file or socket changed. It never sleeps, looks again and
  again, tries again, or passes for being quick enough (T47). Time stands
  behind a wait only as a backstop of 30 seconds, so a broken test ends and
  names what never came; in Rust, `tfii_provider_contract::waits` has it, in
  the Swift tests `until`, in the C# tests `Backstop`, and in the hooks' own
  test `has_ended` (T51).
- A test that counts on a closed socket or descriptor shares no program with
  one that starts a process: a child holds copies of its parent's open files
  until it has begun its own program (T47).
- Where time is the behaviour, a timeout or a settle time, the test moves a
  clock by hand and asserts on that clock. That nothing happens is shown by
  moving the clock past the moment, or by something later in the same order
  arriving first. Only a performance test measures a cost: in instructions
  and cycles where a limit must hold on a busy machine, or else in processor
  time.
- A slower layer keeps only what the faster one cannot know. The table's real
  row heights are asked of a real table; what follows from them is not.

What the pyramid does not show:

- No automated test runs the whole app together: the daemon, a provider, the
  panel and a real desktop meet only by hand.
- `Tfii.PanelWin32.Tests` runs only on Windows, so on a Mac its code is
  compiled, by `csharp-tests`, and no more.
- Whether a test is harmless. Tests must also do no harm to whoever runs
  them: the interface tests were fast, unseen and passing while their panels
  took the keys typed into other applications (T36).

## Tests leave nothing behind

A test run leaves no process running and shows nothing on the screen of
whoever runs it (T21).

- A Rust test that starts a process holds it in
  `tfii_provider_contract::spawned_child::SpawnedChild`, which kills and
  reaps it when dropped, so a failing assertion or a panic stops it too. A
  child run to completion with `Command::output` or `Command::status` needs
  none: the call returns once the child has ended and been reaped.
- A shell test learns that a process has ended by `wait`, or, when it is not
  its child, by reading a named pipe the process holds open (T51).
- A shell test records every process it starts and stops it in its EXIT
  trap; a signal ends the script through `exit`, so the trap runs once and
  the script goes no further.
- The panel's interface tests show real panels fully transparent and
  passing clicks through, and every interface test case fails a test that
  leaves a window anyone could see (products/tfii-panel/TESTING.md).
- `rust-tests` runs every test side by side, each in a process of its own,
  where `cargo-nextest` is installed (`mise run check` brings it, or
  `brew install cargo-nextest`), and one test program after another where it
  is not; the same tests run either way (T49). `cargo-nextest` gives each
  test a process group of its own, so `.githooks/record-test-group.sh`
  starts each test and records its group for the check below.
- `rust-tests`, `swift-tests` and `macos-packaging` run their tests in
  process groups of their own, under a time limit (`cargo test` and
  `swift test` 30 minutes, which `TFII_TEST_TIME_LIMIT_SECONDS` changes). A
  process a test starts stays in its group even once its parent has gone.
  After each stage, passed or failed, `checks.sh` names and stops every
  process still in one of that run's groups whose executable lies under the
  stage's folders (`CARGO_TARGET_DIR`, or `target`, and the panel's
  `.build`), killing one that ignores TERM, and fails the stage. A process
  of another run sharing the folders, as runs sharing a warm target folder
  do, is in another group and left alone, as is one started there by hand;
  a folder matches only as a whole name, so `target` does not hold
  `target-dev`. On the way out, after a failure or a signal, the group
  still running is stopped whole, so a Ctrl-C also ends a packaging suite.
  Executables are read with `lsof` on macOS and `/proc` on Linux, where
  `dash` finds no leftover without a terminal, as it then gives no process
  group of its own; no stage that needs the check runs there. On
  Windows the stages run as before and the check is skipped. The stage
  `leftover-check` (`.githooks/tests/test-leftover-check.sh`, in
  continuous integration in the `rust` job, on macOS) shows the check catching leftovers
  from passing and failing stages, under a path with spaces and one that
  ignores TERM, leaving alone another run's test from the same folder, a
  process in a neighbouring folder and one started beforehand, and a
  signal ending the checks with its own status, a running packaging suite
  stopped.

## Testing deviations

- Nothing in any suite installs into the real `/Applications` or
  `~/Library/LaunchAgents`, loads a launchd job or changes a privacy setting.
  The packaging tests replace launchctl with a stand in and put a tripwire in
  its place on PATH, and sign ad hoc, because the certificate WD12 names is
  only on the author's Mac. Signing with it, and a real install, are the
  author's (below).
- The panel's interface tests never give a window the keyboard, since it
  would take the keys typed into whatever application is in use, and never
  touch the clipboard (T36); the focus decision is tested with a window
  double (products/tfii-panel/README.md), and that the real panel takes
  typing is seen by hand. Their panels are shown fully transparent,
  and a status item a test shows still takes room in the menu bar for the
  moment the test runs.
- Windows suites wait on the Windows machine and its experiments
  (WE11 to WE13).

## Author gates

Each phase's gate in the specification is the author's alone, and no green
run clears one. Outstanding at 14 December 2026, on the author's Mac unless
named:

- WE7: windows from ten applications found and focused, a minimised window
  restored, a revoked permission shown as degraded.
- WE8: tabs from Firefox on the Mac, then Edge, Chrome and Firefox on the
  Windows machine, found and focused, and a private window's tabs absent.
- WE9 and WE14: the panel, its tray icon and menu, the summon link, the
  double tap and a chord, VoiceOver, and the themes judged against Thyme.
- WE10: build and install with the real certificate, then after a reboot the
  double tap summons the panel without opening a terminal, and the success
  criteria of section 19 hold. On macOS 27.3 or later the panel, removed from
  Accessibility first, asks for nothing when it starts, and its double tap
  summons it over other applications (T84). The panel's window about the
  permission opens once, and its button opens the right page of System Settings
  (T84, products/tfii-panel/TESTING.md). Also by eye (T10b, deviation DM2 in
  `packaging/macos`): System Settings, General, Login Items and Extensions,
  under Allow in the Background, lists `tfiid` and
  `tfii-provider-macos-windows` (with the generic icon; checked 14 December
  2026), and Privacy and Security, Accessibility shows the provider with
  the interrobang icon; and
  after upgrading an install that ran the provider bare, its Accessibility
  grant is made once more for `tfii-provider-macos-windows.app` and the old
  entry removed, as `docs/TROUBLESHOOTING.md` says.
