# ADR 0027: Baseline file header and `$MFT` source

Status: accepted (2026-12-03, approved by the maintainer)

## Context
ADR P4-0a (docs/plan.md, track B). `--baseline auto` (P4-5), the nearest-UBR fallback and the Summary must know a baseline's edition, build, UBR and language. Today a file holds only a magic and the normalization version before the `fst` set (`crates/baseline/src/lib.rs`). The only source is the VanillaWindowsReference CSV, which lists clean installs without updates, so updated hosts show many outside-baseline files (viewer-review.md R-1). P4-3 must produce byte-identical output across runs, and a baseline file may be downloaded, so reading it is a trust boundary.

## Decision

**File layout** (all integers `u32` little-endian):

| Bytes | Content |
|---|---|
| 0–7 | Magic `MOZUBL\0\0` |
| 8–11 | Format version, `1` |
| 12–15 | Normalization version (ADR 0012) |
| 16–19 | Header length `N`, at most 4,096 |
| 20 – 20+N | Header: UTF-8 JSON object, below |
| rest | `fst` set, as today |

- `auto` reads only the first `20 + N` bytes of each candidate file.
- Load is refused, with a message, when: the magic is unknown, the format or normalization version differs, `N` is over the limit, or the JSON is not exactly the schema below (unknown or missing keys are errors). An old `NTFSBL` file gets "built by an older mozu; rebuild it with `mozu baseline build`".
- The JSON is written by `serde_json` from a struct with fixed field order and no whitespace, so the same input gives the same bytes.

**Header fields**: `edition` (sorted array of strings), `build`, `ubr` (integers), `language` (sorted array of strings). They are inferred from the input's own paths by the functions the analysis uses for the host ([ADR 0028](0028-host-build-and-language-from-mft.md)), for `--mft` and `--vwr` alike, so comparing a host with a baseline compares like with like.

- **No new metadata flags.** If a fact cannot be inferred, the build fails and names it. One way to get a fact.
- **No source and no build date.** A wall-clock date breaks byte-identical output, and where and when a released baseline was built is in the `mozu-baselines` manifest (ADR 0026). A file is identified by its SHA-256 there.

**`baseline build --mft <$MFT | collection>`**
- Input is read by the same code as `analyze -i` (P4-1): a raw `$MFT`, a directory or a zip.
- Keys: every in-use, non-directory record whose path resolves to the root, through the same resolver and the same `normalize::key` as analysis (ADR 0002 #2). Not-in-use records, orphans and unresolved paths give no key. Files only, as with VWR, so `has_folder` (P2-9e) keeps working.
- Nothing is excluded by name. Keeping the build machine clean is the build procedure's job (`mozu-baselines`).

**Ready-made baselines**: built with `--mft` from collections of new EC2 instances started from license-included Windows Server AMIs, used as published: no Windows Update or other changes before `mozu collect`. Amazon republishes these AMIs monthly with that month's updates, so each month's AMI gives the next UBR, and the same AMI ID gives the same baseline input. Defender and Edge updates that land later change only versioned folders, which P4-4 normalizes. One file per edition, build, language. **Windows Server comes first**: EC2 offers no license-included Windows 10/11, and Server hosts are already analyzed (P2-9e, Simulated-Case-1). Client baselines wait for a way to build them. The machines, procedure and release are in `mozu-baselines` (ADR 0026). VWR CSV stays a supported source (product.md §4).
- Files the AMI adds (EC2Launch, SSM Agent, AWS drivers, `\ProgramData\Amazon`) are in the baseline, so on a non-AWS host a file planted at those paths shows as standard. Accepted: the AMI is used as is.

**Normalization stays a Rust table** in `baseline`. The build tool is the same binary as the analyzer, so there is still no second consumer. This replaces ADR 0012's "move to YAML in Phase 3". **No language normalization**: one baseline per language instead (P4-5 matches it), which amends product.md §7 Q2's leaning.

Not chosen:
- A side file (`.json` next to the `.fst`): two files to keep together and a mismatch to detect.
- A fixed-width binary header: every new field needs a new format version and hand-written parsing; JSON with a closed schema is as strict and already a dependency (ADR 0010).
- A build date from `SOURCE_DATE_EPOCH` or the CLI: a second way to say what the manifest says.

## Consequences
- `baseline`: new layout and header struct; `build` takes the header and an iterator of keys (VWR or `$MFT`); `baseline` gains `serde` (`derive`) and `serde_json` at the versions vetted for `report` in ADR 0010; no new crate in the graph, no `deny.toml` or `supply-chain/` change. Normalization version unchanged (keys are the same).
- `cli`: `baseline build` gets `--mft` only; `--mft` and `--vwr` are mutually exclusive and one is required.
- P4-3 starts after ADR P4-0b is accepted and P4-1 is done (it reuses both).
- `docs/plan.md`: ADR P4-0a points here; drop "build date" and "plus updates … idle use" from its proposal.
- ADR 0012: status gets "Phase 3 YAML clause superseded by ADR 0027" (on acceptance; its decision text is not edited).
- `docs/product.md` §7 Q2: leaning becomes "per build and language, nearest UBR fallback". §4: "Windows Server baselines" leaves the out-of-scope line; client baselines from VanillaWindowsReference CSV only until a build path exists.
- `docs/plan.md` P4-6: the list becomes Windows Server builds from EC2 AMIs (which builds and languages: at that item's H1); its Out of scope becomes client editions. P4-4 and P4-G measure on Server hosts.
- `NOTICE`: nothing.
