# ADR 0029: Drop `cargo-vet`

Status: accepted (2026-12-05, approved by the maintainer)

## Context
ADR 0007 P5 and ADR 0008 made `cargo vet --locked` a CI gate. In practice it records exemptions, not reviews: 123 crates are exempted at exact versions, against 23 fully and 9 partly audited (2026-12-05). Three Dependabot crate updates (`anyhow`, `clap`, `rawzip`) were merged while the `vet` job failed, and the fix would be to bump the exemptions' versions without reading the code. The job adds work on every update and gives no assurance that `cargo deny`, exact pins and a human-reviewed PR do not already give.

## Decision

**Remove `cargo-vet`. The dependency controls are the ones that are actually applied:**

| Control | Where |
|---|---|
| A new crate is an H2 decision, with `build.rs` and proc-macros reviewed explicitly | `.claude/rules/dependencies.md` (unchanged) |
| Exact versions (`=x.y.z`) in `Cargo.toml`; `--locked` in every CI build | `Cargo.toml`, CI (unchanged) |
| Advisories, yanked crates, licenses, sources | `cargo deny check` in CI (unchanged) |
| Updates: a Dependabot PR is merged only after a human reads it; one that adds a crate with `build.rs` or a proc-macro gets the same review as a new crate | PR review |

Not chosen:
- Making `vet` a required check and auditing each update with `cargo vet diff`: real assurance, but a review of every dependency diff for one maintainer; nothing in the threat model (ADR 0007) needs more than the controls above.
- Keeping `vet` as it is: it costs work on every update and certifies nothing.

## Consequences
- ADR 0007: status gains "P5 `cargo-vet` gate superseded by ADR 0029". ADR 0008: status gains "`cargo-vet` part superseded by ADR 0029" (`proptest` stays).
- Delete `supply-chain/` and the CI `vet` job (`.github/workflows/ci.yml`).
- AGENTS.md: drop `cargo vet --locked` from the verify commands and `cargo-vet` from the setup line.
- `.claude/rules/dependencies.md`: drop "From the first dependency on, `cargo vet` must pass".
- `docs/security.md`: drop the `cargo-vet` install line and its part of the Dependencies row; the incident runbook records the decision in the incident note instead of in `cargo-vet`.
- `docs/plan.md`: the items that mention `cargo vet` are done and stay as history.
