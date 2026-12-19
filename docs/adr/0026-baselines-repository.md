# ADR 0026: Baselines in a separate repository

Status: accepted (2026-12-19)

## Context
Ready-made baselines (docs/plan.md P4-6) are built on AWS from Windows Server AMIs that Amazon republishes monthly (ADR 0027). This repo has its own `v*` releases (ADR 0025), and its CI has no cloud credentials.

## Decision
| Topic | Decision |
|---|---|
| Repository | Baselines are built and released in `mozu-baselines`, a separate public repo owned by the maintainer. How it builds them is decided there, within ADR 0027. |
| Cloud access | Only `mozu-baselines` has access to AWS. This repo has none. |
| Tool | Baselines are built with a released `mozu`, verified before use. No Rust code lives in `mozu-baselines`. |
| Release | GitHub Releases of `mozu-baselines`: one file per edition, build and language, plus a manifest. For each file, the manifest gives the SHA-256, the source AMI ID, the build date and the `mozu` version. |
| `mozu` releases | Keep shipping without baselines (ADR 0025 unchanged). |

## Consequences
- `docs/architecture.md`: the repository plan line names this ADR.
- A `mozu` release that changes the normalization version refuses older baseline files (ADR 0012, ADR 0027), so `mozu-baselines` must then release new ones.
- `mozu` does not download baselines: the user passes a file with `--baseline`.
- Data license: open. The maintainer chooses it in `mozu-baselines` before the first published release.
