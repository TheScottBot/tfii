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
| `repository` | the tree wide checks: typography and spelling, naming, the unsafe allowlist, dependency direction, generated file drift, duplicate files | pre-commit; CI `repository-checks` |
| `duplicate-code` | `jscpd` within each language | pre-commit; CI `duplicate-code` |
| `swift-format` | `swift format lint`, strict, on the panel | pre-commit where Swift is installed; CI `macos-panel` |
| `clippy` | clippy over the workspace | pre-push; CI `rust` |
| `rust-tests` | every Rust test in the workspace | pre-push; CI `rust` |
| `typescript` | the browser extension: `tsc`, `eslint`, its tests, its build | pre-push; CI `typescript` |
| `swift-build`, `swift-tests` | the panel and its tests | pre-push on macOS; CI `macos-panel` |
| `swift-release` | the panel's release build links only the release Rust library | pre-push on macOS; CI `macos-panel` |
| `macos-packaging` | the packaging scripts: assemble and sign ad hoc, install into and uninstall from temporary home folders with a stand in for launchctl, and the edge cases probed in testing (`probe-packaging-t10.sh`) | pre-push on macOS; CI `rust` on macOS |
| `macos-release` | the whole macOS release built and signed ad hoc | CI `macos-panel` |
| `experiment-kit` | the Windows experiment kit | pre-push on Windows; CI `experiment-kit` |
| `commit-messages` | every commit message after the history baseline | CI `repository-checks` |

The nightly workflow, `.github/workflows/nightly.yml`, runs Miri and the fuzz
targets apart, since they take about fourteen minutes.

## Testing deviations

- Nothing in any suite installs into the real `/Applications` or
  `~/Library/LaunchAgents`, loads a launchd job or changes a privacy setting.
  The packaging tests replace launchctl with a stand in and put a tripwire in
  its place on PATH, and sign ad hoc, because the certificate WD12 names is
  only on the author's Mac. Signing with it, and a real install, are the
  author's (below).
- The panel's interface tests cannot make a window key, since a test runner
  has no active app; the decision is tested with a window double
  (products/tfii-panel/README.md).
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
  criteria of section 19 hold. Also by eye (T10b, deviation DM2 in
  `packaging/macos`): System Settings, General, Login Items and Extensions,
  under Allow in the Background, shows `tfiid` and
  `tfii-provider-macos-windows` with the interrobang icon, and so does
  Privacy and Security, Accessibility for the provider and the panel; and
  after upgrading an install that ran the provider bare, its Accessibility
  grant is made once more for `tfii-provider-macos-windows.app` and the old
  entry removed, as `docs/TROUBLESHOOTING.md` says.
