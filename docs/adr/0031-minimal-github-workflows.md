# ADR 0031: Only `ci.yml` and `release.yml` in `.github/`

Status: proposed

## Context
`.github/` holds five files: `ci.yml`, `release.yml`, `dependabot.yml` (Actions and cargo updates, ADR 0007 P8), `advisories.yml` (daily `cargo deny check advisories`, ADR 0007 D2) and `fuzz.yml` (weekly fuzzing, ADR 0013). For one maintainer, the scheduled jobs and the Dependabot PRs are work that arrives whether or not the code changed. The maintainer wants `.github/` cut to the two workflows that run on a change or a release.

## Decision

**Keep `ci.yml` and `release.yml`. Delete `dependabot.yml`, `advisories.yml` and `fuzz.yml`.**

| Was | Now |
|---|---|
| Dependabot updates SHA-pinned actions and crates | A human updates a pin or a crate in a normal PR, reviewed as before (`.claude/rules/dependencies.md`) |
| Daily `cargo deny check advisories` | `cargo deny check` in CI on every push and PR (unchanged) |
| `ci.yml`: 9 jobs, `permissions` per job | 3 jobs, same checks: `lint` (fmt, deny, viewer JS, guard tests, zizmor, gitleaks), `test` (3 OS; coverage on Linux), `collect-windows`; `contents: read` at the top |
| Weekly `cargo fuzz` in CI | `fuzz/` stays; run it locally (`cd fuzz && cargo fuzz run -O <target>`) |

Not chosen:
- Keeping Dependabot for Actions only: still a stream of PRs; pins only need to move when a human chooses to.

## Consequences
- A new RustSec advisory against an unchanged `Cargo.lock` surfaces only on the next push or PR.
- Pins age until a human bumps them; zizmor in CI still flags known-vulnerable actions on the next run.
- Fuzzing runs only when someone runs it.
- ADR 0007: status gains "P8 Dependabot and D2 superseded by ADR 0031". ADR 0013: status gains "CI schedule superseded by ADR 0031" (the `fuzz/` workspace stays).
- `docs/security.md`: drop Dependabot and daily advisories from the controls and the runbook.
