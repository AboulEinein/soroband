# Contributing

Thanks for your interest in Soroband. Bug reports and ideas go in [issues](https://github.com/AboulEinein/soroband/issues/new/choose); open an issue before a pull request larger than a fix, so we can agree on the approach first. [`docs/README.md`](docs/README.md) maps the documentation; the roadmap is in [`docs/plan.md`](docs/plan.md).

Coding agents start from [`AGENTS.md`](AGENTS.md), which lists the rules every change follows and the documents to read first. People can read it the same way.

## Requirements

- macOS 14 or later
- Xcode with the current macOS SDK
- Rust stable: `rustup` for universal builds (it adds the `x86_64-apple-darwin` standard library); Homebrew's `rust` is enough for `--host` builds and `scripts/install.sh`

## Building

```sh
scripts/build.sh            # core, soroband command and Release app (universal; needs rustup)
scripts/build.sh --host     # the same for this Mac's architecture only
scripts/install.sh          # build, sign, install into /Applications and ~/.local/bin, launch
scripts/package.sh          # universal, ad hoc signed build/Soroband.dmg and its checksum, as a release ships
```

A release is a version tag (`v0.1.0`) pushed by the maintainer: `.github/workflows/release.yml` runs CI, `scripts/package.sh`, and publishes the DMG with the version's section of [`CHANGELOG.md`](CHANGELOG.md) as its notes. The tag, `core/Cargo.toml`'s version and the app's `MARKETING_VERSION` must agree. To check a build before the tag, run the workflow by hand (Actions › Release › Run workflow, or `gh workflow run release.yml --ref <branch>`): it stops before publishing and keeps the DMG as an artifact. Pull requests run CI only.

For development, `scripts/verify/run-app.sh` builds and launches the Debug app and prints its PID; `soroband debug state --json` (from `core/target/debug/soroband`) shows what it displays. The full set of verification tools is in [`docs/verification.md`](docs/verification.md#running-the-app).

Tests:

```sh
(cd core && cargo test)
scripts/verify/snapshots.sh                                   # snapshot tests; --record writes new baselines
xcodebuild -project app/Soroband.xcodeproj -scheme Soroband test  # all Swift tests
```

The prototypes still run on their own:

```sh
# Engine prototype: per-app internet bytes for 40 s, polling every 5 s
(cd prototypes/meter-probe && cargo run --release -- 40 5)

# UI prototype with fake data, launched in the menu bar
prototypes/ui-spike/run.sh
```

## Pull requests

- One topic per pull request. Open an issue first for anything larger than a fix. Roadmap work is one milestone per branch and pull request, as [`docs/plan.md`](docs/plan.md#how-the-work-runs) describes.
- Commit messages follow [Conventional Commits](https://www.conventionalcommits.org/) (`feat(core): ...`, `fix(app): ...`).
- The description follows [`.github/PULL_REQUEST_TEMPLATE.md`](.github/PULL_REQUEST_TEMPLATE.md): the summary, the evidence (the test that failed and now passes, screenshots for visible changes), the performance section and the merge danger. Agents write it with the `pr` skill in `.claude/skills/pr`.
- Tests go red when the behavior breaks, and a change to the app is shown running. [`docs/verification.md`](docs/verification.md) has the tools and what each milestone must show.
- CI runs `cargo fmt --check`, `cargo clippy -D warnings`, `cargo test`, `xcrun swift-format lint --strict --recursive app` (`xcrun swift-format format -i -r app` fixes the formatting; any finding `lint` still reports after that needs a hand edit), the Swift tests other than the snapshot tests, and an unsigned Release build (Apple silicon on a pull request, universal on `main`). A pull request that changes only documents or `prototypes/` skips them. Snapshot tests depend on the Mac's fonts and macOS version, so run `scripts/verify/snapshots.sh` locally when a view changes.
- A domain term that is added, renamed or retired is updated in [`GLOSSARY.md`](GLOSSARY.md) in the same pull request.
- Soroband runs all day, so every change respects the budget in [`docs/design.md`](docs/design.md#performance-budget): idle CPU ≤ 0.1% (a live speed in the menu bar is an accepted exception, see `docs/plan.md` M6), memory ≤ 25 MB with no window open. If your change touches the engine or a long-lived view, include before and after measurements.
- Soroband reads counters and metadata only. Changes that inspect packet contents or send data off the Mac will not be accepted.
- Kernel recordings used as test fixtures are anonymized before they are committed (see `core/README.md`).
- Maintainer work is reviewed by a fresh blind reviewer each round, as [`docs/review.md`](docs/review.md) describes.
