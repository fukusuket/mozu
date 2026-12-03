# ADR 0026: Baselines in a separate repository

Status: proposed (2026-11-29)  <!-- a human changes this to accepted (AGENTS.md H2) -->

## Context
ADR P4-0a (docs/plan.md) leaves open where ready-made baselines are released: a `mozu-baselines` repo release, or a directory next to the binary. Baselines change monthly and need cloud credentials to build ([mozu-baselines ADR 0001]). This repo has its own `v*` releases (ADR 0025), many PRs, and agents at work.

## Decision
| Topic | Decision |
|---|---|
| Repository | `mozu-baselines`, a separate public repo owned by the maintainer. It holds the workflows and the Terraform configuration ([mozu-baselines ADR 0001]). No Rust code: it runs released `mozu` archives. |
| Cloud trust | Only `mozu-baselines` is trusted by AWS. This repo has no cloud trust at all. |
| Release | GitHub Releases of `mozu-baselines`. The tag is `<YYYY-MM>.<n>`, where `n` is the release number within that month, starting at 1, so a re-run never needs a used tag and never collides with `v*`. Assets: one baseline file per edition, build and language, plus `manifest.json` and `SHA256SUMS`, and an `actions/attest-build-provenance` attestation for each baseline file. A release is a draft until a human publishes it. Releases are immutable once published, and release tags are protected ([mozu-baselines ADR 0001]). |
| File header | As decided in ADR P4-0a. Not defined here. |
| Manifest | A release asset only; the list of releases is its history. One entry per baseline file: file name, SHA-256, edition, build, UBR, language, source (`aws-ami:<ami-id>`), the `mozu` version and archive SHA-256s used, the normalization version, and the S3 key and version ID of the collection it was built from. |
| Pinned tool | New builds use one pinned `mozu` release; the rebuild check ([mozu-baselines ADR 0001]) uses the archives recorded in each manifest, verified the same way. The pin covers the SHA-256 of two archives: `x86_64-pc-windows-msvc`, for `collect` on the instance, and `x86_64-unknown-linux-musl`, for `baseline build` on the runner. Each archive is checked against its pin and with `gh attestation verify --repo <owner>/mozu` before it is extracted. A normalization change in `mozu` reaches baselines only when the pin is bumped. |
| Binary archive | `mozu` releases keep shipping without baselines (ADR 0025 unchanged). |
| Hardening | As ADR 0007 P8, detailed in [mozu-baselines ADR 0001]. |

## Consequences
- GitHub (maintainer): create `mozu-baselines` and its settings ([mozu-baselines ADR 0001]).
- `docs/architecture.md`: the repository plan line names this ADR (on acceptance).
- `docs/plan.md`: ADR P4-0a's "where released" points here. P4-7's location becomes `mozu-baselines`.
- How `mozu` fetches baselines is out of scope here. P4-5 excludes downloading, and `mozu baseline update` gets its own ADR.
- Data license: open. Choose CC0-1.0 or CDLA-Permissive-2.0 before the first published release, and state it in `mozu-baselines`' `LICENSE`. This ADR gives no legal opinion.

[mozu-baselines ADR 0001]: https://github.com/fukusuket/mozu-baselines/blob/main/docs/adr/0001-build-ci-on-aws.md
