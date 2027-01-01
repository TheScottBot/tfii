![tfii: The fuck is it? I know it's open, I just can't find it](docs/images/banner.svg)

# tfii

**The fuck is it? finds things that are already open. It does not open new
things.**

tfii is a local utility for macOS, with Windows to follow, that keeps one
searchable registry of what is already open on the computer: windows, browser
tabs and, through later providers, other things a person works with. A
search panel, summoned by a double tap of Right Command, finds any of them by
typing and focuses it, without the user needing to know which application
holds it. Nothing leaves the machine, nothing is written to disk, and nothing
is ever launched. The specification is [docs/SPECIFICATION.md](docs/SPECIFICATION.md).

<p align="center">
<img src="docs/images/tfii-demo.gif" alt="The search panel finds an invoice among 24 browser tabs from the word &quot;invoice&quot; and brings that tab to the front, then finds a Terminal window from the word &quot;deploy&quot;">
</p>

<p align="center"><em>A demonstration with invented windows and tabs: the panel and its results are
tfii's own, and the desktop behind it is drawn.</em></p>

## What is here

Several products implement one contract, the tfii protocol, and share code
(the engineering datum's Module B). Each product directory has its own
README, tests and records.

| Directory | What it is |
|---|---|
| [`shared/`](shared/README.md) | The protocol, its generated types and codec, the client library, the provider contract suite, the generators, the repository checks, the theme files and the drawn panel renderer |
| [`products/tfiid/`](products/tfiid/README.md) | The daemon: the registry, search and the socket every other part talks to |
| [`products/provider-macos-windows/`](products/provider-macos-windows/README.md) | The macOS window provider, which reads and raises windows through Accessibility |
| [`products/tfii-cli/`](products/tfii-cli/README.md) | `tfii`, the command line client |
| [`products/tfii-panel/`](products/tfii-panel/README.md) | The macOS search panel and its menu bar icon |
| [`products/browser-bridge/`](products/browser-bridge/README.md) | The browser extension and its native messaging host |
| [`products/provider-win32-windows/`](products/provider-win32-windows/README.md) | The Windows window provider (WE11), built and tested but not yet packaged |
| [`products/tfii-panel-windows/`](products/tfii-panel-windows/README.md) | The Windows search panel (WE12), so far without its window |
| [`packaging/macos/`](packaging/macos/README.md) | The macOS release build, signing, installer and uninstaller (WE10) |
| `third_party/` | Vendored files, each with its provenance and digests |

## Building

Rust is pinned by `rust-toolchain.toml`, which rustup installs on first use.
The browser extension and some checks need Node.js and `pnpm install`; the
panel needs Xcode. From the repository root:

```sh
cargo build --locked --workspace
pnpm install --frozen-lockfile
sh products/tfii-panel/scripts/build-rust-library.sh
(cd products/tfii-panel && swift build)
```

Each product's README says how to build it from inside its own directory.

## Is it for you

tfii lists the titles of your open windows and the titles and addresses of your
browser tabs. Any program you run, under your own account, can ask it for that
list, and can ask it to bring something to the front. That is on purpose: a
script, or a tool working for you, finds things as you do.

- **It suits you** if you trust the programs you run, as on most people's own
  computers.
- **To share less,** the browser extension's options can leave whole sites out,
  or send only each tab's site and title, or its title alone
  ([how](products/browser-bridge/README.md#how-much-is-shared)). Private windows
  are left out unless you turn them on.
- **Do not install it** where a program you run must not see what you have open,
  such as on a computer that handles other people's confidential records.

Nothing is sent over a network. [SECURITY.md](SECURITY.md) says what tfii does
and does not protect against, and [PRIVACY.md](PRIVACY.md) what it reads.

## Installing on macOS

macOS ties a permission to the certificate a program is signed with. Make one of
your own first, once, so that a rebuild keeps tfii's Accessibility grant; each
build then asks for the password you choose:

```sh
sh packaging/macos/setup-signing.sh
```

Then build and install:

```sh
sh packaging/macos/build-release.sh
sh packaging/macos/install.sh
```

With [mise](https://mise.jdx.dev) (`brew install mise`, then `mise trust` here
once), `mise run refresh` does both and restarts tfii, and installs nothing if
the build fails. `mise tasks` lists the other tasks in `mise.toml`, such as
`check`, which runs the checks a push runs, `stage`, which runs one of them,
`hooks`, which installs the git hooks, and `firefox:publish`, which has Mozilla
sign the Firefox add-on (products/browser-bridge/README.md). `signing:setup`
makes the certificate. mise is optional: each task only calls a script.

**Another browser?** tfii signed with a certificate works with Edge, Chrome and
Firefox. To use another, run `mise run browser:add`, drag the browser in, check
who signed it and type yes; then run `mise run refresh`. Not every browser can
be added, and it tells you when one cannot.

Without a certificate, `build-release.sh --identity -` builds too, and the grant
must then be given again after every build. `install.sh --dry-run` shows every step first, and
`uninstall.sh` removes everything the installer placed.
[packaging/macos/README.md](packaging/macos/README.md) covers both, and
[docs/TROUBLESHOOTING.md](docs/TROUBLESHOOTING.md) covers permissions. From
macOS 27.3 you may allow tfii every app or only some; it lists the others by name.

### Installing with Homebrew

This comes with v0.3.1. It needs
[Homebrew](https://brew.sh), a Mac with Apple silicon and macOS 15 or later
(27.2 or later for v0.3.1), and neither Rust, Xcode, Node.js nor mise:

```sh
brew install thescottbot/tap/tfii
tfii-setup
```

The first command downloads tfii and the second installs it for you, since
Homebrew may not write in your home folder. If tfii's icon is not in the menu bar
after that, open `tfii` from the Applications folder in your home folder. Run `tfii-setup` again after each
`brew upgrade`, and `tfii-remove` before `brew uninstall tfii`. The package is
signed by its author and not checked by Apple; [SECURITY.md](SECURITY.md) says
what installing it trusts. It works with Edge, Chrome and Firefox only: another
browser can be added only by building tfii yourself.

**Before macOS 27.2 tfii is unverified.** Its automatic tests pass on macOS 15
and 26, but nobody has used it there by hand.

## Working on tfii

Turn on the git hooks, once in every clone:

```sh
sh .githooks/install.sh
```

[.githooks/README.md](.githooks/README.md) says what they check.

## Documents

- [docs/SPECIFICATION.md](docs/SPECIFICATION.md): the contract of what tfii is
- [IMPLEMENTATION_DEVIATIONS.md](IMPLEMENTATION_DEVIATIONS.md): every departure from it
- [TESTING.md](TESTING.md): every check and suite, and the author's gates
- [SECURITY.md](SECURITY.md): trust boundaries, accepted risks and limitations
- [PRIVACY.md](PRIVACY.md): what is indexed, what is never stored, and what each permission is for
- [CHANGELOG.md](CHANGELOG.md): changes per release
- [IMPLEMENTATION_LOG.md](IMPLEMENTATION_LOG.md): each phase's status
- [WORK_TRACKER.md](WORK_TRACKER.md): who holds which task

## Where it came from

Written from scratch against its specification, under the author's
engineering datum, version 3.1. Its working name gave its identifiers the
prefix W. Releases are signed with a certificate of tfii's own (WD12).

## Licence

MIT, held by TheScottBot: [LICENSE](LICENSE).
Files from elsewhere keep their own licences, listed in
[THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
