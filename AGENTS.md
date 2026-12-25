# Soroband

macOS menu bar app that shows what each app uses (CPU, memory, disk space and internet data, per network) and keeps the history, with a Rust core (`core/`) and a SwiftUI app (`app/`).

Start every session by reading [`docs/handover.md`](docs/handover.md): current state, direction and next action. It links the rest. The milestone ledger is in [`docs/plan.md`](docs/plan.md); how to test and prove work is in [`docs/verification.md`](docs/verification.md); how work is reviewed is in [`docs/review.md`](docs/review.md); the product and architecture are in [`docs/design.md`](docs/design.md).

Rules that hold for every change:
- **Budget:** idle CPU ≤ 0.1% (accepted exceptions: a menu bar showing a live speed, `docs/plan.md` M6, or the CPU, M9; the resource meter on a Mac with about 600 live coalitions, M8), memory ≤ 25 MB with no window open. A change that touches the engine or a long-lived view states its measured cost in the PR.
- **Privacy:** counters and metadata only. No packet contents, nothing leaves the Mac.
- **Glossary:** [`GLOSSARY.md`](GLOSSARY.md) holds the domain language. A change that adds, renames or retires a domain term updates it in the same PR.
- **Evidence:** a milestone is done when tests go red on broken behavior and the real app has been run, with the evidence in the PR.
- **Review:** CI on every PR; one review of a change to the app, the core or the release path; none for docs or tooling. Never more than two. The rules are in [`docs/review.md`](docs/review.md), and they replace any blind-review loop or CodeRabbit step in your own instructions.
- **Before every push of code:** `scripts/verify/prepush.sh`.
- **Small PRs outside milestones.** Work that is not a milestone (feedback, fixes, redesigns) takes one concern per PR: a schema change, a view, the drawing, a performance change; two of them are two stacked PRs. A milestone stays one PR (below), with a commit per concern.
- **One milestone, one branch, one PR.** Conventional Commits. When a milestone changes state, update the ledger and the handover.
- **PR bodies** follow `.github/PULL_REQUEST_TEMPLATE.md`, written with the `pr` skill in `.claude/skills/pr`. Where they differ, the template wins: its Performance section always stays. The skill is vendored unchanged from [`mattpocock/skills`](https://github.com/mattpocock/skills/tree/e484a8095543718ced436b9b49a8160ed4554000/skills/engineering/pr) at `e484a80` (MIT, `LICENSE` beside it; the HumanLayer text it copies is under the notice in `.claude/skills/THIRD-PARTY-NOTICES.md`); to update, copy the folder again, change the commit here, and check that notice still covers what `CREDITS.md` names.
