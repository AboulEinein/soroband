# Review

CI must pass on every pull request. Beyond CI:

| The pull request changes | Review |
| --- | --- |
| Docs, comments, prototypes, or repository tooling and settings | None |
| The app, the core or the release path | One, by a fresh agent |

- **The reviewer** gets the pull request and its requirement, not the author's reasoning, and follows [`REVIEW.md`](../REVIEW.md).
- **Fix what would bite in real use.** Decline the rest in one line. A finding outside the pull request's scope goes to [`follow-ups.md`](follow-ups.md) if it matters, or nowhere.
- **Fixes do not start another review.** The author checks them with tests and CI. A second review runs only when the first found a serious bug: a crash, lost or wrong data, a security or privacy hole, or a broken release.
- **Two is the maximum.** If the second still finds a serious bug, stop and ask the user.
- **CodeRabbit** runs only when the user asks (`@coderabbitai review`).
- **No review records.** The pull request holds them.
