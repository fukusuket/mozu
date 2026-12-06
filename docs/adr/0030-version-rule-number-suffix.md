# ADR 0030: Normalization rule 4 takes a `-<number>` suffix

Status: accepted (2026-12-06, approved by the maintainer)

## Context
Updated images keep Defender in `ProgramData\Microsoft\Windows Defender\Platform\<version>`, e.g. `4.18.24090.11-0` ([viewer-review.md](../research/viewer-review.md) R-1). ADR 0012 rule 4 does not match it because of the `-0`. So every Defender file is outside the baseline on a host with another platform version. WindowsApps package folders and Edge version folders already match rule 4.

## Decision
- **Rule 4 also matches a version followed by `-` and one or more decimal digits.** The whole token, suffix included, becomes the `VER` placeholder.
- Anything else after `-` (empty, letters, a second `-`), and a `-` inside the version, keeps the token literal.
- **The normalization version goes from 2 to 3.** Baseline files built under version 2 are refused (ADR 0012).

## Consequences
- `crates/baseline/src/normalize.rs`: `is_version` and `NORMALIZATION_VERSION`, with unit tests for Defender, WindowsApps, Edge and look-alikes.
- Existing baseline files must be rebuilt with `mozu baseline build`.
- ADR 0012's status notes that rule 4 is amended by this ADR.
