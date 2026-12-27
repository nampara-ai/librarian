# Librarian review for Root

## December 27 integration handoff

**Pin the inputs before consolidation.** [PR 117](https://github.com/nampara-ai/librarian/pull/117) is on main at `6b097f9`. The tested engine is `7bd7995`. The measurement and tooling snapshot is `6ba86b0`. Claude's reviewed tip is `ddc5758`. Preserve the unpublished Studio changes separately and recheck overlap after applying them. This review covers GitHub objects only.

Git 2.56.1 produced a clean dry merge of main and this snapshot, with four overlapping paths including Studio spelling. The two experimental branches share nineteen commits through `240a0e8`. A direct dry merge of those branches returned 19 conflicting paths, including the worker, parser, table placement and Studio supervisor. Review deltas individually. Portions of the first two subsequent vision changes already have local counterparts. Check ruled-table proposals (`dac3033`) and partial replies (`98d6394`) against the advisory safeguard. Treat a closing HTML tag as syntax evidence only. Isolate image export (`ddc5758`) and test cancellation, stale assets and repeat export. These commands leave the working tree and branch tips unchanged. The final command should return status 1.

```sh
git merge-base 6ba86b0 ddc5758
git merge-tree --write-tree 6b097f9 6ba86b0
git merge-tree --write-tree 6ba86b0 ddc5758
```

**Establish the product baseline before merging.** Run the [independent-copy harness](review/cpu-recheck/REPRODUCE.md) first. Save a paired CLI and Studio result on identical, privately staged PDFs before and after each parser change. The [CLI worker](crates/librarian-cli/src/parse_cmd/worker.rs) loads the configured structure models. [Studio import](crates/librarian-native/src/studio/mod.rs) passes `modelled: None` and `drawing: None`. [PDF parsing](crates/librarian-native/src/parse.rs) separately gates form survey and markup on the Studio flag. Enabling the models alone leaves the form difference in place.

Use a fresh form with actual widget values, a table with repeated amounts under a spanning header, a two-column scan and a deliberately unreadable page. Import, save, reopen, edit, undo, publish and reopen the exported evidence. Check each field's source page, region and word mapping, project revision, row label, complete header path, sign, unit and value. Equal word counts can hide a swap. Include cancellations, missing models, explicit refusals and unresolved regions in the delivery denominator. Repeat on the installed 8 GB machine with networking blocked and one heavy job at a time. Capture peak memory, swap, time to first usable page and time to publish.

**Decide where to spend compute.** The [latest full comparison](review/cpu-recheck/README.md) measures Standard with all structure models. The reserved splits deserve their own line. These are repeated regression checks.

| Reserved cases | Standard + structure | [DWS Agentic](review/teacher-trial/agentic.json) | Gap in points |
| --- | ---: | ---: | ---: |
| [Tables, 292](review/cpu-recheck/pb/guard-standard-table-table.json) | 79.42 | 84.77 | 5.35 |
| [Formatting, 226](review/cpu-recheck/pb/guard-standard-text-text_formatting.json) | 73.91 | 79.08 | 5.18 |
| [Text, 253](review/cpu-recheck/pb/guard-standard-text-text_content.json) | 84.64 | 89.18 | 4.54 |

Gaps use unrounded scores. Even an offline selector given the answers and allowed to pick one of the four complete Markdown outputs separately per task reaches at most 85.50, 76.10 and 85.96 on the full suites. That calculation bounds whole-document switching among these four outputs. Use routing to save time. Generate new region-level candidates for row ownership, reading order and heading hierarchy. Keep complete document families separate for evaluation. Count both recovered fields and newly damaged fields. Hold every consequential disagreement for inspection.

## December 27 CPU recheck

Start with the [guarded build and paired benchmark results](review/cpu-recheck/README.md). See the [reproduction steps](review/cpu-recheck/REPRODUCE.md) and run `python3 -B review/cpu-recheck/verify.py` to cross-check the aggregate receipts. Standard OCR with the local structure models improves the measured ParseBench profile. Nutrient DWS Agentic still leads on all three measures. Fast is the native baseline. Verify financial fields, names and dates on source pages. Earlier comparison graphics use other reference versions.

## Update for the careful table reader

The table vision pass is advisory. Two real model replies corrupted previously correct grids during offline testing. The final reader retains the earlier extraction on every page. Detailed evidence and remaining failures appear in the [teacher report](review/teacher-trial/README.md). Use the [supervised pilot protocol](review/teacher-trial/PILOT.md) before relying on any extracted amounts.

The [earlier integration checks](review/teacher-trial/README.md) include the teacher experiment. The Agentic reference uses normalized outputs submitted in [ParseBench PR 250](https://github.com/run-llama/ParseBench/pull/250), rescored on the same 1,010 PDF inputs as Librarian. The earlier scorecards below preserve historical comparisons. Use the December 27 recheck for current claims. The earlier graphics cannot substantiate a sweep.

The integration follows the archive at `9cf08872`. Review the [engine comparison](https://github.com/nampara-ai/librarian/compare/9cf08872b6106e8a3a979f1ce091a8f443cb1839...c6b3febdd6e01e25ec2393ad20423e70df6c57a5), [replay procedure](review/teacher-trial/REPRODUCE.md) and [decision rules](review/teacher-trial/PLAN.md). Inspect the row and column associations of financial figures and the failure path for a missing vision service before authorizing a legal pilot.

## Earlier finish-line archive

This branch starts at Claude's [240a0e8](https://github.com/nampara-ai/librarian/commit/240a0e8a12d4dc698b61496cd825f9e2f1d0ce62). The ten engine commits end at [a697872](https://github.com/nampara-ai/librarian/commit/a697872de2a0a0db036f87bad3d9f30da06e0a92). The remaining commits add the review files. The source and scores describe the December 26, 2026 candidate.

[Engine changes only](https://github.com/nampara-ai/librarian/compare/240a0e8a12d4dc698b61496cd825f9e2f1d0ce62...a697872de2a0a0db036f87bad3d9f30da06e0a92) · [Engineering report](review/reports/Librarian-Finish-Line.txt) · [Scorecard and sources](review/scorecard/) · [All six original packages](review/packages/) · [Commit correspondence](review/source-map.json)

## Start here

Compare the code at the two pinned endpoints. Review uncertain text layers, decimal fragments and OCR fallbacks first. Then check geometry, headings and rendering. Keep benchmark ground truth out of parser decisions. The headline scores use selective local OCR. Structural classifiers and CPU OCR assets are part of that path.

```sh
git diff --stat 240a0e8 a697872 -- crates docs README.md
git log --reverse --oneline 240a0e8..a697872
python3 review/verify.py
```

Fetch full history for commit checks. The offline verification checks archive members, checksums, source trees and the recorded score comparisons. Repeating the actual evaluations requires the [external inputs and pinned revisions](review/evidence/06-finish-line/checks/sources.txt), local engines and the [evaluation notes](review/evidence/06-finish-line/checks/README.txt). Several scripts record the original Linux testing workspace and require its named directories. See [build and run instructions](review/evidence/06-finish-line/START-HERE.txt) for engine setup. The two optional review tools run separately.

## What to challenge

1. On 44 reserved heading pages, Librarian scored 81.82 against the archived 84.83. Both new DP-Bench gains came from development pages. Include unlabeled titles, narrow panels and bilingual court scans in a fresh independent acceptance set.
2. A plausible wrong number in the hidden text can survive ordinary parsing. Exercise the [numeric review utility](review/evidence/06-finish-line/number-review/) on real forms, especially omissions, broken decimals and rotated pages. Review source crops before changing critical fields. The synthetic studies included repeated underlying forms.
3. The [language suggestion tool](review/evidence/06-finish-line/checks/script5/) handles Bengali and Sinhala with operator confirmation. Check mixed batches, unfamiliar typefaces and accidental script switches. The language studies used generated pages.
4. The selective OCR timing improved across eight alternating pairs on four logical Linux CPUs. The OCR-off timing check was inconclusive. Reproduce both on the intended 8 GB Mac mini. The [test harness](review/evidence/06-finish-line/checks/lab6/compare-speed.py) includes per-file time through output publication. Keep the [earlier timing failure](review/evidence/06-finish-line/checks/portable-summary.json) in view.
5. Check interoperability for Rust callers constructing Element literals with the new display field. Older JSON defaults it to false. Test clean installation, offline engine checks and failure recovery before shipping.

## Evidence by stage

| Stage | Browse scripts and reports | Original ZIP |
| --- | --- | --- |
| Prototype | [Fast Lab](review/evidence/01-fast-lab/) | [Lab](review/packages/Librarian-Fast-Lab.zip) |
| Table reconstruction | [Fast Structure](review/evidence/02-fast-structure/) | [Structure](review/packages/Librarian-Fast-Structure.zip) |
| Selective vision | [Fast Vision](review/evidence/03-fast-vision/) | [Vision](review/packages/Librarian-Fast-Vision.zip) |
| Scan reading | [Scan Reading](review/evidence/04-scan-reading/) | [Reading](review/packages/Librarian-Scan-Reading.zip) |
| Recovery and OCR routing | [Scan Recovery](review/evidence/05-scan-recovery/) | [Recovery](review/packages/Librarian-Scan-Recovery.zip) |
| Heading and CPU changes | [Finish Line](review/evidence/06-finish-line/) | [Final](review/packages/Librarian-Finish-Line.zip) |

The original ZIP files preserve all 629 entries, including the original Git bundles, patch files, source archives and historical graphics. Each evidence directory exposes the text files directly and includes a CONTENTS.json index. Run a package's original manifest check from a fully unpacked copy of its ZIP. The [historical graphics](review/history/) cover earlier builds and settings. Use the [final scorecard](review/scorecard/Librarian-Scorecard.png) for this candidate.

The benchmark build in the original reports is baf1bad. GitHub recreated the commits with new metadata. Each original and GitHub commit has the same Git tree, verified through [source-map.json](review/source-map.json). To recover the original IDs, extract the final ZIP and fetch its bundle from a local clone with the base commit. The private-use warning in the first prototype describes repository visibility at that earlier stage. Its two patch contexts are present in the public base revision.

Keep these research assets on the review branch. The code-only comparison is the appropriate starting point for integration.
