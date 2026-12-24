# Review rules

For a reviewer of this repository; the `pr-review` skill reads them with `CLAUDE.md`. When a review runs is in [`docs/review.md`](docs/review.md).

- **Report what would bite in real use:** wrong numbers, crashes, lost data, a broken budget or privacy rule, a behavior change with no test. Leave out style, wording and unlikely edges of internal tooling.
- **Say which findings are serious:** a crash, lost or wrong data, a security or privacy hole, or a broken release. Only these can lead to a second review.
- **Look past the diff.** Read the callers of each changed function, and everything that keeps a copy of changed state, the UI process's snapshot included.
- **Check the limits** of each new entry point: a C function in `ffi.rs`, a `soroband` argument, a setting, a debug URL.
