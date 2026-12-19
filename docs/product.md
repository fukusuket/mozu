# Product

What we build and why. How: [architecture.md](architecture.md). When: [plan.md](plan.md).

Name: `mozu`. The current analyzer inputs are `$MFT` and `$UsnJrnl:$J`; the collector also acquires `$Boot` and `$Secure:$SDS`.

## 1. Problem

Find what an investigator should look at on a Windows host **even when event logs were wiped**, using only NTFS metadata, in tens of minutes, without forensic expertise.

| # | Problem today | How we solve it |
|---|---|---|
| P1 | Event logs are routinely deleted; log-based tools (Hayabusa) then see nothing | Use only `$MFT` / `$J`. Detect the log deletion itself (`.evtx` deletes in USN) |
| P2 | Full forensics is slow (days to image, transfer, process) | Collect only `$MFT`, `$J` (sparse part stripped), `$Boot`, `$Secure:$SDS`: tens to hundreds of MB |
| P3 | Commercial tools are expensive | OSS, single binary, no install |
| P4 | MFT parsers output CSV with no guidance | Show only rule matches, each with the matched condition, evidence values and a plain-language explanation |
| P5 | Normal Windows activity drowns the signal | Subtract a Windows baseline and filter by time window |
| P6 | Results are hard to share | One self-contained HTML report, opens offline in any browser |
| P7 | IoCs/signatures miss unknown tools | Surface "not in the Windows baseline" regardless of known-bad patterns |

Out of reach from NTFS metadata (stated in the UI): who or which process created/ran a file, file content (except resident data), whether a file was executed, activity older than the USN journal.

## 2. Target users

| | Persona | Need |
|---|---|---|
| **Primary** | IT admin at a small/mid company, not a security specialist, first responder to ransomware or an EDR alert | Collect from USB, open a report, understand the next step without NTFS knowledge |
| Secondary | In-house CSIRT/SOC (non-vendor) | Consistent rules and baselines across hosts; use next to Hayabusa |
| Secondary | Security staff with little budget (public sector, education, healthcare, small MSPs) | Free; subtract their own golden image |
| Tertiary | DFIR professionals | Drill down to raw records; CSV/JSONL export |

Design priority: the primary user must never get stuck. Expert detail goes into detail views and exports.

## 3. Differentiation

| | **mozu** | MFTECmd / `mft` crate | usnjrnl-forensic | Hayabusa | Commercial suites |
|---|---|---|---|---|---|
| Purpose | NTFS triage: what to look at | Parsing | Parse + correlate + report | Event log triage | Full forensics |
| **Windows baseline diff** | **Core** | No | No | n/a | Hash sets only |
| Time-window focus | Yes | No | Yes | Yes | Yes |
| Rules | Sigma (SigmaHQ + own) | No | Own | Sigma | Proprietary |
| Works after log wipe | Yes | Yes | Yes | No | Yes |
| Explains matches | Yes | No | Partly | Yes | Partly |
| Status | New | Active | Archived 2026-07 | Active | Paid |

Relationship to Hayabusa: complementary. Hayabusa extracts events from logs; this tool extracts files and file activity from the filesystem.

## 4. MVP

**Goal:** the primary user collects from one Windows 10/11 client and, within 30 minutes, opens an HTML report and knows what to check first.

| # | In scope |
|---|---|
| M1 | `collect`: single Windows x64 exe; reads the raw volume; writes `$MFT`, `$J`, `$Boot`, `$SDS`, `meta.json` into one zip |
| M2 | `analyze` also accepts files collected by KAPE, Velociraptor or FTK Imager |
| M3 | Parse `$MFT` and USN V2/V3; V4 records are reported, not parsed |
| M4 | Path resolution with sequence checks and Rewind; each path is `resolved` / `inferred` / `unknown` |
| M5 | Baseline diff against a file chosen by the user: built with `baseline build`, or a ready-made Windows Server one |
| M6 | Sigma detection with single-event rules |
| M7 | `--from/--to` filters the view (detection always runs on everything); warn when the window is not covered by the USN journal |
| M8 | Self-contained HTML: Summary, Findings, Outside-baseline files |
| M9 | CSV and JSONL with every row, for the user's own tools |

Out of scope for MVP: released client (Windows 10/11) baselines (clients use VanillaWindowsReference CSV; released baselines are Windows Server, [ADR 0027](adr/0027-baseline-file-header-and-mft-source.md)), baseline sources other than the supported VanillaWindowsReference CSV, `$MFT` and released baseline database, automatic baseline selection or download, correlation rules, Timeline and File detail screens, Japanese UI, Hayabusa/Takajo output format, owner SID, multi-host comparison, YARA, WASM, server mode, `$LogFile`, non-NTFS.

| Success criterion | Target |
|---|---|
| Collection to report, one client | ≤ 30 min |
| Collected size (compressed) | ≤ 100 MB |
| Analysis of 1 GB `$MFT` + 32 MB `$J` | ≤ 1 min, ≤ 2 GB RAM |
| Outside-baseline entries in the window | < 5 % of all entries |
| Non-experts reach the report using only the manual | Usability test, ≥ 3 people |

## 5. CLI

Complete for the MVP; no further commands or flags are planned. Recipes: [usecases.md](usecases.md).

```
mozu collect        [-v C:] [-o collection.zip]
mozu analyze        -i <$MFT | collection.zip> [--usn <$J>] [--baseline <file>] [--rules <dir>]...
                    [--from DATE] [--to DATE] [--tz +09:00]
                    [-o report.html] [--csv timeline.csv] [--jsonl timeline.jsonl]
mozu baseline build (--vwr <csv> | --mft <$MFT | collection.zip>) -o <file>
```

If the window is not fully covered by USN, warn: "No USN data before 2026-09-25; absence of findings in that range does not mean nothing happened."

## 6. UI

| Screen | Content |
|---|---|
| Summary | Edition, window, USN coverage, baseline used; labeled counts (critical, high, outside-baseline in window, deleted `.evtx`); key events; "what this report cannot tell you" |
| Findings | Level → time; filters by level, rule, window, facts |
| Outside-baseline files | All outside-baseline files in the window, counted per folder |

Severity is shown as text, not color alone. Filter state is kept in the URL hash.

## 7. Open questions

| # | Question | Current leaning |
|---|---|---|
| 2 | Baseline granularity | Per build and language, chosen by the user ([ADR 0027](adr/0027-baseline-file-header-and-mft-source.md)) |
| 3 | Rule level criteria | Based on false-positive tolerance; see [ADR 0016](adr/0016-rule-levels-by-false-positive-tolerance.md) |
| 4 | Collector code signing | Sign from MVP |
| 5 | Report size limit for file servers | MVP targets clients; spill out-of-window data to CSV |
