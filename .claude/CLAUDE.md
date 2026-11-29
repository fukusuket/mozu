@../AGENTS.md

## Claude Code
- Path-scoped rules in `.claude/rules/` load automatically; `.rs` files are auto-formatted by a hook.
- Use plan mode for H1: the plan you submit must list the behaviors/tests to write. Skip plan mode only for one-sentence diffs.
- During iteration run checks per crate (`cargo clippy -p <crate> --all-targets -- -D warnings`, `cargo nextest run -p <crate>`; for `crates/report/src/viewer.js`, `node --test crates/report/tests/js/*.test.mjs`); run the full set before reporting done.
- Before calling a plan item done, run the `plan-reviewer` subagent on the item (`.claude/agents/plan-reviewer.md`). Do not act on style suggestions.
- Skills: `/spike <S1-S4>` runs a Phase 0 spike; `adr` records a decision.
- When compacting, keep: current plan item, files changed, commands run and their results.
