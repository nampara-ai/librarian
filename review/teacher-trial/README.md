# Librarian on CPU, December 26, 2026

**Release decision.** Keep Fast as the default. Use local OCR and structure models on difficult scans. Keep the vision reader opt-in and the distilled student outside production. Require a reviewer to check consequential facts against the source PDF. The tests found silent numeric placement failures, including some where two readings agree. A pilot with human verification is the next step. Unattended use for client matters remains blocked.

This report supersedes the performance claims in the older [finish-line material](../../ROOT-REVIEW.md). Retain the earlier comparisons for their original reference versions. Use the individual rows below when describing current performance. They measure different configurations on different tasks. Scores are on a 0 to 100 scale, higher is better.

## OpenDataLoader DP-Bench

| Run | Overall | Reading order | Tables | Headings | Seconds for 200 |
| --- | ---: | ---: | ---: | ---: | ---: |
| Fast, OCR off | 91.40 | 93.53 | 84.12 | 87.55 | 1.40 |
| Selective OCR | 92.27 | 94.73 | 84.12 | 88.07 | 22.97 |
| Selective OCR + all structure | 93.52 | 95.56 | 92.20 | 87.93 | 187.46 |
| Standard OCR + all structure | **94.41** | **96.31** | **94.11** | **88.39** | 384.11 |
| Nutrient output archived in OpenDataLoader | 88.51 | 92.50 | 70.81 | 81.90 | n/a |
| Nutrient Standard 1.3.0, vendor report | 88.90 | 92.60 | 73.90 | 82.40 | n/a |
| Nutrient Vision 1.3.1, vendor report | 93.30 | 95.90 | 93.80 | 86.80 | n/a |

One profile, `--ocr=standard --structure=all`, exceeds the [published Vision row](https://github.com/PSPDFKit/pdf-to-markdown/blob/main/docs/benchmarks.md) by 1.11, 0.41, 0.31 and 1.59 points respectively. The vendor publishes rounded scores from a separate run on the same named corpus. We have no paired Vision output, execution on the same host or independent replication of those margins. A 0.31-point difference on 42 table documents can move easily. Treat this as a promising comparison. Avoid claims of a statistically confirmed win, faster processing than the vendor, or comparable accuracy from Fast.

We scored 200 documents for overall and NID, 42 for TEDS and 107 for MHS. The overall is the evaluator's document score. The baseline uses the [archived predictions](https://github.com/opendataloader-project/opendataloader-bench/tree/7af1d8f4d0c09f51ea1a5c6ba5f66e993286d109/prediction/nutrient) with the same pinned scorer. The archived version is distinct from the two vendor rows. We ran no Nutrient binary.

### Reserved half against archived predictions

| Standard OCR + all structure | Eligible | Librarian | Archive | Difference | Paired 95% interval | Won / tied / lost |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Overall | 100 | 94.06 | 89.39 | +4.67 | +2.44 to +7.21 | 60 / 1 / 39 |
| Reading order | 100 | 95.96 | 92.72 | +3.23 | +1.59 to +4.97 | 61 / 1 / 38 |
| Tables | 25 | 92.33 | 70.15 | +22.18 | +10.46 to +35.10 | 17 / 5 / 3 |
| Headings | 44 | 86.67 | 84.83 | +1.85 | -3.46 to +7.09 | 22 / 1 / 21 |

The paired intervals use 10,000 PDF resamples within the even-numbered split. The heading interval includes zero. These intervals apply to the archive alone. Results on frequently measured benchmarks are regression evidence. Prior development on public splits, related files and selection across multiple profiles limit generalization claims.

The CPU affinity for each DP run was four logical CPUs on a shared Linux AMD EPYC 9V74 host with about 9.7 GiB of RAM. Multiple experiments ran concurrently on the larger worker. Fast used four parser jobs, the Selective structure run used two and the Standard structure run one. Each timing is a single wall-clock observation including output, with PDFium and local CPU engines. The system path excluded external OCR tools. A Mac mini, sustained throughput, peak memory on a dedicated device and relative speed remain unmeasured. Standard with structure took about 1.92 seconds per page in this run.

[Fast and Selective](dp-pair.json) · [Selective with structure](dp-structure.json) · [Standard with structure and paired intervals](dp-standard.json) · [Intermediate recheck](dp-recheck.json) · [Final recheck](dp-stable.json)

## ParseBench v1

| Run | Tables, 503 | Formatting, 456 | Text, 506 |
| --- | ---: | ---: | ---: |
| Fast | 73.52 | 57.74 | 74.13 |
| Selective OCR | 74.19 | 71.61 | 84.71 |
| Selective OCR + all structure | 82.37 | 74.02 | 85.03 |
| Nutrient DWS Agentic, public Markdown rescored locally | 86.13 | 77.75 | 88.73 |

[Public submission](https://github.com/run-llama/ParseBench/pull/250) · [Prediction revision](https://huggingface.co/datasets/llamaindex/ParseBench-results/tree/201e7101eea84c7f04e5d71076c1e7b989a7a589/results/nutrient_dws_agentic) · [Rescore](agentic.json) · [Librarian runs](pb/) · [Reproduction](PARSEBENCH.md)

We verified matching PDF bytes across revisions for the 503 table inputs and 507 text inputs. The evaluator ran the normalized submission's Markdown and our Markdown through the same local v1 adapter with LLM normalization off. Formatting used 456 applicable cases out of 476. Text content used 506 cases. These are local comparisons with a public submission. Upstream normalization and different leaderboard versions can produce different scores. We did not measure chart fidelity, visual grounding, cost or live provider behavior. Standard OCR with structure was measured on DP-Bench only.

Table structure added 8.18 points over Selective on the full table task. There were 183 improvements, 67 declines and 253 unchanged scores. The reserved table score rose from 68.40 to 78.83, with Agentic at 84.77. The full table gap is 3.76 points. The reserved split groups pages by source. Full results combine both splits. Structure raised formatting by 2.41 points and text by 0.32 points on the full runs. Formatting improved on 82 eligible cases and declined on 34. Text improved on 133 and declined on 79. The formatting and content deficits to Agentic are 3.73 and 3.70 points.

## Integration and regression evidence

The branch starts at `9cf08872`. The initial port of [Claude's table reader](https://github.com/nampara-ai/librarian/commit/8ce6c66e4b4119a5671483aafb484f6e64d91f03) plus source checks is `659a7b2`. It uses the local LightOnOCR service to propose arrangements for table strips. Output words come from the source or prior OCR. The model cannot supply an invented word directly to the table. A source word can still be wrong or occupy the wrong cell.

The DP pair and both Selective structure suites used that first integration. Fast and Selective parsed all 1,010 ParseBench inputs per mode on both builds. All 2,020 corresponding Markdown files matched. The DP pairs matched in Markdown and layout excluding timing. The harness reused scores where Markdown and scoring configuration matched. All public model-on gains here measure the effect of enabling existing structure engines. The new `--structure=careful` path is separate.

Commit `ee1b821` added numeric row and gutter checks and supplied the Standard DP run and original teacher replay. Commit `deed69f` records the [trial plan](PLAN.md) and scripts. The first blind replay exposed a second failure during reconstruction. Commit `85d168c` checks the exported table and sends candidate pages to review. At that revision, disagreement about a claimed word’s row, column, spans or table dimensions returned the earlier layout. An accounting failure stops parsing. The reason and tier travel with the layout export. Earlier layouts need verification too.

We evaluated [Claude's follow-up](https://github.com/nampara-ai/librarian/commit/eb50514996e84669339a679a46d9e526669cc269) in `b346171`. Body-only column estimation dropped correct training proposals from 24 to 17 and eligible training ledgers from 22 to 15. The benchmark candidate `579c8f4` restored heading evidence. It retains a narrow grouped-header rule with fixed anchors, matching dimensions, empty slots and body support. It excludes automatic transfers of occupied cells across columns. The feature tests cover occupied neighbours and insufficient evidence. [Rejected variation](body-only.json) · [Fit](body-only-fit.json)

We repeated Fast and Selective at `579c8f4` on all DP and ParseBench inputs. Both DP Markdown and layout hashes excluding timing matched the integration. The ParseBench recheck compared Markdown fingerprints across the same 2,020 outputs. All 2,020 matched byte for byte across the completed runs.

**Failed attempts.** Under concurrent workloads the [extra qualification runs](concurrent-failures.json) had three failed Selective text batches. Two attempts used an intermediate binary and one used the benchmark candidate. Each exited with status 1 and empty stderr. The first harness discarded stdout on failures. The first change to capture it used an unsupported Python keyword and failed after a nonzero parser exit. We corrected and tested the failure logger with a synthetic error. The original file-level causes are unknown. A resource bottleneck remains a hypothesis. Exclude all three incomplete runs from scoring. Never assume an incomplete batch succeeded just because some files exist. The isolated four-worker run of the benchmark candidate completed all 507 text files in 156.33 seconds with the same Markdown hash as the initial integration. Its receipt is stable-selective-text-receipt.json. Treat concurrent execution under load as an unresolved reliability risk.

The advisory follow-up at `c6b3feb` touches careful mode, its checkpoints, job scheduling and help. It fingerprints the selected server and any explicit PDFium binary for resumable careful PDF runs. Combined careful line and table reading defaults to a single file worker to reduce timeout risk on the shared server. The public benchmark configurations leave both careful flags off. The measured release binaries predate that advisory change. We checked the follow-up with a debug CLI build, 12 native structure tests, one checkpoint digest test, offline vision replay and a server startup failure check. The cycle also passed 46 core layout tests, six offline comparison tests, Rust formatting and workspace Clippy with warnings denied. Full platform CI and throughput on a client machine remain to be verified.

The [baseline](sweep-base.txt), [integration](sweep-combined.txt) and [benchmark candidate](sweep-stable.txt) each attempted the same 1,530 PDFs from six pinned open-source regression collections. Each parsed 1,475 files covering 3,102 pages. The remaining 55 comprised 32 password-protected files and 23 damaged or invalid PDFs. The Fast sweep reported no crashes, timeouts or accounting errors. These checks establish completion and word accounting on this corpus. Content accuracy needs separate labels.

## What the teacher learned

LightOnOCR 3, a local 0.8B quantized model, read 24 rendered synthetic ledgers through llama.cpp b13726 on CPU. The successful calls took 1,159 seconds in aggregate. A separate 99-second aborted call was discarded and repeated. Raw HTML appeared on 23 pages, matched shape on 19, and exactly matched cell contents on 16. The Rust replay matched proposals to source word IDs. The independent generator checked the entire normalized cell matrix and every word assignment. Twenty-two pages qualified, two were discarded. This is supervised filtering on synthetic training data, with a known whole-table crop.

A depth-limited decision tree trained on 465 boundaries and 117 interior word pairs plus synthetic spacing variations. It chose one split near 0.4414 times the font size. The [frozen student](student.json) was fixed before evaluating the other documents. On the government competition set, 123 of 128 pages provided usable labels. Among 14,962 adjacent pairs with a native decision, Fast missed 142, a fixed one-em rule missed 239 and the student missed 644. On the 16 inventory controls, Fast missed zero and the student missed 94 of 423. **Automatic correction failed the acceptance test.** The student has no path to production output.

A separate diagnostic combines the student threshold with repeated alignment of numeric edges. It flagged 92 of 127 annotated fused boundaries in the competition set. Its 120 alerts included 17 false positives and 11 without sufficient labels. It missed all ten annotated fusions on the first synthetic exhibit set and produced one false alert. Keep it as a research tool. The [overlap screen](overlap.json) checked exact file bytes and normalized page text against the other benchmark corpora. It cannot rule out related templates, unknown model pretraining or duplicates on unhashable pages.

[Teacher run](teacher-run.json) · [Competition](competition.json) · [Practice](practice.json) · [Inventory](inventory.json) · [Exhibits](exhibits.json)

## Why the export check matters

The training stress test used one correct proposal and six attempted perturbations per ledger. In the first build, 48 of 168 attempts ended in incorrect adoptions. The first repair reduced this to zero in the training cases. On 48 independently generated legal cost exhibits, the same repair still allowed 44 incorrect adoptions in 336 replays. Eight came from correct source proposals. Final reconstruction could silently move words after the placement logic accepted a grid.

The pre-advisory guard at 579c8f4 checks source geometry, contradictory assignments, missing figures, and equality of the complete source-word to cell map after reconstruction. Eligible pages get an explicit review reason for either an adoption or a retained earlier layout. The 579c8f4 replay of the original 48 accepted 16 correct proposals, declined 32 correct proposals and declined all 288 altered ones. This is an in-sample regression check after the repair.

For the subsequent independent replication, a separate generator produced 72 fresh tables. The initial frozen guard admitted 68 of 72 correct proposals. It declined all 391 altered ones, with 41 no-op row swaps excluded. The 579c8f4 guard reproduced those aggregate counts. Perturbations share the same source documents. Treat 72 as the number of underlying documents. A declined proposal leaves the prior output in place, including any error already there.

On a further 24 documents with 52 merged headings, the initial Fast result exactly matched all anchors, normalized texts, spans and header roles on 22 pages. With a correct HTML proposal supplied on each page, the 579c8f4 reader used 22 proposals and kept two previous layouts. All 24 provisional grids matched. The experiment starts with ideal proposals for known crops. The specific restoration of earlier header spans also requires model regions, covered separately by the Rust test.

**Release blocker discovered with real replies.** The first six replication pages also went through one-shot LightOnOCR. Fast produced three exact tables. The earlier automatic path accepted two proposals and damaged two previously correct tables, leaving one exact result. All 391 altered synthetic proposals had been declined. This small diagnostic exposed a failure those tests missed. The same six replies on the advisory reader preserved all three originally correct grids and confirmed zero proposals. On the 24 merged-heading controls, advisory review confirmed 20 readings and kept 22 correct grids. The two potential repairs now require a human decision.

The final reader performs a provisional reconstruction. It compares the tables in order, including dimensions, cell anchors, spans, header flags, source word order and text. It always returns the earlier table and surrounding content. Whole-page routing records a match, conflict or inconclusive reading. This avoids any change to a financial figure through the additional vision pass. OCR or the earlier structure model may already have read a value incorrectly. The benchmark results above use those earlier paths.

We ran four further real model calls on the next preselected inputs of the same 72-document corpus. These four were unseen by the actual teacher trial. Both the experimental and advisory checks declined all four replies, leaving three original exact tables. Across all ten calls the advisory pass found zero fully corroborated proposals. These are small one-shot diagnostics. The full vision path has no demonstrated accuracy or time benefit for the user. Keep it off by default.

[Original six replies after the change](advisory.json) · [Further four, experimental](followup-previous.json) · [Further four, advisory](advisory-followup.json) · [Merged headers, advisory](merged-advisory.json)

The managed host denied the private Unix socket for llama-server. A separate startup check returned exit code 1 with no Markdown. The live `--structure=careful` service, crop selection, restart handling, and combined OCR plus vision throughput on a supported client host remain open. Neither benchmark table includes a score for that mode.

[Before](placement-before.json) · [First repair](placement-after.json) · [Final ledger regression](placement-final.json) · [Initial blind test](blind-before.json) · [Same exhibits after repair](blind-after.json) · [Independent guard replication](replication.json) · [Merged headers](merged-result.json) · [One-shot model replies before the change](teacher-replication.json)

## How much work a reviewer has left

We parsed the PDFs directly and rendered each into a second image-only PDF at 150 dpi in grayscale. A whole-grid pass needs one detected table and equality of the normalized matrix. Numeric cells include dates and IDs. The score checks values at the expected row and column, so one shifted column can cause many mismatches. It does not measure dollar losses. Report native and scanned versions separately because they share the same content.

| Corpus and rendering | Base exact | All structure exact | Pages flagged by disagreement | Base numeric errors flagged | Base numeric errors missed |
| --- | ---: | ---: | ---: | ---: | ---: |
| 48 exhibits, native | 34/48 | 35/48 | 14/48 | 12/14 | 2 |
| 48 exhibits, scans | 15/48 | 31/48 | 36/48 | 31/32 | 1 |
| 72 fresh documents, native | 60/72 | 55/72 | 16/72 | 11/12 | 1 |
| 72 fresh documents, scans | 21/72 | 46/72 | 51/72 | 46/47 | 1 |

Native base uses Fast. Scan base uses Selective OCR. Adding structure recovered 25 more exact grids on the second scan set, with a five-grid loss on its digital originals. On the native sets, Fast classified 14 and 12 pages as deterministic despite numeric discrepancies. The new [offline comparison tool](COMPARE.md) checks the same document twice and identifies disagreements by page and cell. Two agreeing outputs can share a wrong number. It never marks a document safe or changes either reading.

On the second scan set, structure increased exact numeric coordinates from 1,779 to 3,892 of 4,214. One of the 19 residual pages with a numeric discrepancy in the structure result passed the disagreement check. A reviewer still needs the original image. See [first run](exhibit-quality.json), [first comparison](paired-exhibits.json), [second run](replica-quality.json) and [second comparison](paired-replica.json).

## Handoff

* Start with the [reproduction guide](REPRODUCE.md). Run `python3 review/teacher-trial/verify.py` for checks across aggregate receipts and `python3 review/verify.py` for the original bundle.
* Review the [pilot protocol](PILOT.md). Prioritize verification of amounts under the correct label, date, entity, sign and unit. Evaluate a fresh multilingual and degraded-scan corpus before expanding use. The tests here cannot establish generalization to real client files.
* For the next student, isolate new training data by source and template. Collect diverse cells with independently verified labels, including difficult mixed scripts, narrow gaps, repeated dollar amounts and long headers. Compare with both Fast and simple geometric baselines. Keep the public suites and every document in this report out of training.
