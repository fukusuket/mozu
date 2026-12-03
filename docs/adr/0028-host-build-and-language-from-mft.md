# ADR 0028: Host edition, build and language from `$MFT`

Status: accepted (2026-12-03, approved by the maintainer)

## Context
ADR P4-0b (docs/plan.md, track B). `--baseline auto` (P4-5) and the baseline header (ADR 0027) need a host's edition, build, UBR and language. KAPE, Velociraptor and FTK input has no `meta.json`, and ADR 0024 keeps these out of `meta.json` so every input works the same way. The registry is out of reach (inputs are NTFS metadata only). Edition already comes from `$MFT` (P2-9e, `analyze::sku_folder`).

## Decision
Each fact is read from the names of **directories that exist** at fixed paths, compared ASCII case-insensitively. Nothing else is guessed. The same functions serve both inputs:
- `$MFT`: in-use directory records, through the analysis path resolver; not-in-use records are ignored.
- VanillaWindowsReference CSV (`baseline build --vwr`, ADR 0027): the parent folders of the listed files' raw paths, before normalization.

| Fact | Read from | Value | When absent |
|---|---|---|---|
| Edition | each directory right under `\Windows\System32\spp\tokens\skus\` (P2-9e, unchanged) | sorted set of names, as on disk | empty set |
| Build, UBR | each directory right under `\Windows\WinSxS\` whose name starts `amd64_microsoft-windows-os-kernel_`; its 4th `_`-separated token parsed as `<major>.<minor>.<build>.<ubr>` (each a decimal `u32`) | the highest version, compared as a 4-tuple; `build` and `ubr` are its last two parts | unknown |
| Language | each directory right under `\Windows\System32\` whose name has the shape `ll-CC` or `ll-Ssss-CC` (`l`, `S`, `C` ASCII letters; 2–3 `l`, 4 `S`, 2 `C`) and that holds at least one in-use `*.mui` file | sorted set, written `ll-Ssss-CC` with lower-case language, title-case script and upper-case region | empty set |

- **Highest kernel version, not newest timestamp.** WinSxS keeps superseded kernels until cleanup; the highest version is the installed one. A staged update waiting for a reboot already counts, which is what a baseline should match (files on disk, not the running kernel).
- **Language is a set.** A host with a language pack has several folders; P4-5 matches the set against the baseline's.
- **A token that does not parse is ignored**, not an error (attacker-made names are data, ADR 0002 #4).
- **Shown, not hidden.** The Summary shows the inferred values next to the baseline's, so a wrong inference (a planted `os-kernel` folder needs admin rights) is visible to the user.
- Only `amd64` hosts get a build. Other architectures show "unknown" (MVP builds are x64, ADR 0027).
- `meta.json` is not read for these facts, even when present.

Not chosen:
- `\Windows\System32\ntoskrnl.exe`'s version: it is in the file's resource data, not in NTFS metadata.
- `$Boot` or `$Volume` fields: they describe the volume, not the OS build.
- Registry hives (`SOFTWARE`): file contents, outside the inputs.
- The most frequent language folder: a count, not a fact.

Hand check (Done when): the inferred values on the local hosts against the known value.

| Hosts | Known | Edition | Build.UBR | Language | `os-kernel` folders / `ll-CC` folders seen |
|---|---|---|---|---|---|
| Simulated-Case-1 ×3 | Server 2025 Standard 26100.1742 (VWR match, abused-folders.md) | | | | |
| Yamato CTF ×9 | Windows 7 SP1 6.1.7601 | | | | |

## Consequences
- `analyze`: functions for build/UBR and language beside `sku_folder`, with unit tests (highest of several, unparsable tokens, `x86_`/`wow64_` look-alikes, `.mui`-less and mis-shaped language folders, deleted directories).
- `report`: Summary rows `Build` and `Language` beside `Edition` (P4-5 adds the comparison with the baseline).
- `baseline build` (`--mft` and `--vwr`) fills the ADR 0027 header from these functions; the hand check also runs them on the VWR CSV used for Simulated-Case-1.
- `docs/plan.md`: ADR P4-0b points here.
- No new dependency, no `pub` item outside what P4-3 and P4-5 name.
