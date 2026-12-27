# Librarian CPU recheck, December 27, 2026

**Decision.** Keep Fast as the default. For accuracy on this ParseBench comparison, Standard OCR with all structure models gives the strongest measured row. The best production profile trails DWS Agentic in all three categories. Supervise real matters. The [pilot protocol](../teacher-trial/PILOT.md) still applies, with particular care for numbers, names, exhibits, dates, language transitions and relationships between rows and headers.

[Scope fixed before evaluation](PLAN.md) · [Safety review](SAFETY.md) · [Reproduce](REPRODUCE.md) · [Builds and hashes](builds.json) · [Offline verification](verify.py)

The release candidate is 7bd7995, identified by `guard` in the receipts. All performance numbers below use the same release executable unless a comparison is explicitly named. The earlier scratch label `final` means c64a876, the first candidate before the safety review. `switch` is an experimental predecessor and `baseline` is 4e461c3. The small-print trials are development evidence. No training, test-specific rules, edits to benchmark labels, per-case holdout inspection or page selection based on scores took place in this cycle. The two long-running public benchmarks have been used repeatedly in this project. Treat them as regression and comparison evidence. The independent controls below carry their own limitations.

## Branch review

I checked Claude’s branch first and again during final validation. The last three changes through [ddc5758](https://github.com/nampara-ai/librarian/commit/ddc57583a8efe34c9c6b64f7ceb1fb4736a0b253) expand optional vision review for ruled tables, handle complete HTML tables in truncated replies and add image export. The four profiles below run without that optional vision path. This branch leaves those features separate. The earlier advisory safety decision stands.

## ParseBench v1

Scores are multiplied by 100. Higher is better. Each row uses a single fixed profile across all documents. The table task used 503 files. Formatting had 456 applicable cases among 476. Content had 506 applicable cases. The two text tasks shared 507 input files. We used the same pinned v1 evaluator, Markdown adapter, rules and offline normalization setting for both systems. We evaluated Nutrient's [published DWS Agentic predictions](https://huggingface.co/datasets/llamaindex/ParseBench-results/tree/201e7101eea84c7f04e5d71076c1e7b989a7a589/results/nutrient_dws_agentic). We ran no Nutrient executable. [Published prediction hashes and original PDF comparison](../teacher-trial/agentic.json) · [Local runs](pb/)

| Fixed profile | Tables | Formatting | Text |
| --- | ---: | ---: | ---: |
| Fast, OCR off | 73.52 | 57.74 | 74.13 |
| Selective OCR | 74.19 | 71.61 | 84.71 |
| Selective OCR + all structure | 82.37 | 74.02 | 85.03 |
| Standard OCR + all structure | 82.63 | 74.53 | 85.29 |
| Nutrient DWS Agentic | 86.13 | 77.75 | 88.73 |

Compared with the [previous Selective plus structure row](../teacher-trial/README.md), the newly measured Standard configuration changed scores by +0.260, +0.510 and +0.260 points in table, formatting and text order. This comparison includes a change in OCR policy. Standard used OCR on 71 table pages and 319 text pages. Selective with structure used 22 and 188. At the previous Selective plus structure setting, table and formatting scores stayed flat and text regressed by 0.00084 points. The Standard row describes a configuration result. No claim of an equivalent code-driven lift is supported.

We also recompiled the parent with the same settings for a paired Selective OCR check without structure. Across 507 inputs, the [text rescore](pb/baseline-selective-text-text_content.json) found three changed Markdown files among its 506 eligible cases. The guarded build improved one content score and lowered two. The net change was -0.000013 points and formatting was unchanged. The receipt treats the parent as candidate with the guarded build as reference. All earlier common engine hashes matched. The new runner verifies 16 additional script files.

| Standard with structure relative to Agentic | Point difference | Paired 95% interval | Won / tied / lost |
| --- | ---: | ---: | ---: |
| Tables | -3.50 | -5.74 to -1.58 | 179 / 144 / 180 |
| Formatting | -3.22 | -5.78 to -0.69 | 114 / 228 / 114 |
| Text | -3.44 | -4.30 to -2.61 | 158 / 58 / 290 |

Differences use unrounded scores. Intervals resample source groups with replacement 10,000 times. The filename rule found 94 groups for tables, 456 for formatting and 506 for text. The rule can miss related sources. These descriptive intervals omit uncertainty from repeated testing, new populations and profile selection.

**The largest measured component gaps.** On tables, row record match is 74.97 vs 79.47 and cell-content similarity is 88.26 vs 90.88. On formatting, title accuracy is 70.94 vs 75.34 across 401 cases. Styling is 81.17 vs 82.45 across 363. The code measure has five examples. On content, order is 79.71 vs 85.24 across 490 and correctness is 87.95 vs 90.46 across 506. Each pair includes eligible examples for that component. Components have different weights and denominators. These gaps guide experiments. They do not isolate the causal effect of an individual feature.

### How much could a perfect switch between the four modes help?

The [separate diagnostic](../../tools/bench/comparison/routing_limit.py) reproduced every individual profile score from the saved Markdown. It then used the answer key to select the highest score for each input within each metric. That gives an optimistic limit on selecting one whole output per document among the four tested profiles. Each category can even make a different choice for the same input. This calculation cannot ship. No per-case choices were retained or fed to the parser.

| Category | Best fixed | Ideal choice of two structure profiles | Ideal choice of four profiles | DWS Agentic |
| --- | ---: | ---: | ---: | ---: |
| Tables | 82.63 | 82.76 | 85.50 | 86.13 |
| Formatting | 74.53 | 74.78 | 76.10 | 77.75 |
| Text | 85.29 | 85.49 | 85.96 | 88.73 |

Even this idealized selector would fall short by 0.63 points on tables, 1.65 on formatting and 2.77 on text. For the next iteration, compare candidate interpretations of individual regions. Evaluate reading order across columns and title hierarchy against fresh labels. For tables, preserve the original text and geometry while testing how values attach to header paths and rows. Require checks for damaged previously correct records.

[Tables](limit-table.json) · [Text and formatting](limit-text.json)

## OpenDataLoader DP-Bench

| Profile | Overall | Reading order | Tables | Headings |
| --- | ---: | ---: | ---: | ---: |
| Fast | 91.40 | 93.53 | 84.12 | 87.55 |
| Standard OCR + all structure | 94.41 | 96.31 | 94.11 | 88.39 |
| Nutrient predictions archived in the benchmark | 88.51 | 92.50 | 70.81 | 81.90 |

All 200 documents contribute to overall and reading order, 42 to tables and 107 to headings. Fast produced identical Markdown to the recompiled [parent](dp-baseline-fast.json). Standard exactly reproduced the [previous run's](../teacher-trial/dp-standard.json) Markdown digest. Its reserved even half scored 94.06 overall vs 89.39 in the archive. Paired intervals on that half are positive for overall, order and tables. The heading gap of 1.85 has an interval from -3.46 to 7.09 points. The archive is distinct from DWS Agentic and vendor-reported Vision figures. [Fast](dp-guard-fast.json) · [Standard](dp-guard-standard.json)

**Hardware.** Shared Linux AMD EPYC 9V74, nine logical CPUs visible, about 9.7 GiB RAM, CPU inference. Each benchmark invocation was restricted to at most four logical CPUs. Other runs shared the host. Fast took 2.59 seconds for its 200-page DP parse. Standard used 233.88 seconds, 101 OCR pages and 200 structure pages. This is a single observation under changing load. An 8 GB Mac mini, peak memory under dedicated use and sustained throughput remain unmeasured. The strongest mode requires local OCR and layout/table models. The Fast row uses neither optional engine family.

## Concurrent OCR

The [three historical attempts](../teacher-trial/concurrent-failures.json) exited with status 1 and empty stderr. The original runner discarded the JSON stream. The old hard-link staging method exposed a race. Creating or deleting a sibling link changes the file's inode change time on Linux, which the parser checks during the read. Reproducing that signature gives a supported explanation for the historical failures. The missing streams prevent definitive attribution.

In both the [parent](concurrency.json) and [guarded](concurrency-guard.json) experiments, six quiet hard links worked. During forced sibling activity all six linked files tripped the source-change check. Bytes and modification times remained intact. The process returned 1 with empty stderr. Six isolated copies passed under the same activity. Two simultaneous batches of six copies produced matching Markdown with complete OCR and accounting. The real source guard remains active. The runner now stages independently hashed copies, retains private failure streams, rejects incomplete, reused or degraded exports, and records recovered retries separately.

The earlier Standard run on c64a876 recovered two table files with retries under contested memory. The guarded Standard rerun needed zero retries. Both Standard runs have identical Markdown digests for each part. Across the four guarded profiles there were 0 retried files in 4,040 file parses. Each profile reuses the same 1,010 inputs. No accepted run had a reduced-mode warning or an accounting failure.

The separate Standard DP run recovered one worker retry. On a successful retry the CLI can omit the worker fault. A [diagnostic build](../../tools/bench/comparison/retry_probe.py) logged fault categories at the worker recovery site. Two further runs using the same 200 DP files and three workers each had zero retries and identical Markdown to the scored run. [Replay one](retry-one.json) · [Replay two](retry-two.json). The reason for the recovered retries remains unknown. Successful retries and historical status-1 exits are separate observations.

## What generalized

**Sparse native ledgers.** Alternating debits and credits can leave every numeric column incomplete. The new path aligns repeated compact labels to values using the drawn columns. It keeps the earlier section heading interpretation, requires a value for every label and rejects ambiguous alignments. On 12 synthetic ledger layouts it moved from 0 to 12 exact tables and 8 to 110 of 110 amounts in the right cells. All 12 fully ruled controls stayed exact. Twenty-four shifted or unpaired controls retained their prior Markdown and cells. These are related templates from a single generator. [Before](ledger-baseline.json) · [After](ledger-guard.json)

**Public trial balances.** Six pages from two publications, with one independent transcription reconciled to the displayed totals. Fast stayed at 130/148 named rows and 129/147 amounts. Standard stayed at 144/148 and 143/147. Standard did better on ruled entries, with 42/42 vs 25/42, and worse on borderless entries, with 93/97 vs 96/97. Both got 9/9 in the blank-row control. The check requires a unique named unmerged row with both columns correct and does not penalize unrelated additional rows. This small diagnostic found zero net benefit from the changes. [Method](../../tools/bench/comparison/PUBLIC_LEDGERS.md) · [Fast](guard-public-fast.json) · [Standard](guard-public-standard.json)

**Currency spacing.** The retained rule preserves narrow gaps at decimal and grouping punctuation within a recognized currency string. It keeps digit-to-digit gap detection active. On 12 development scans it improved correctly placed numeric cells from 592 to 598 of 600, with 5 to 8 exact grids. The broader version reached 600 and 10, and exposed a case that could turn adjacent printed fields into one amount. Two split amounts remain in the safer variant. On the separate series without currency symbols the result stayed at 579/600 numeric cells and 4/12 whole grids. Both native variants on that second series kept 12/12. [Parent](controls-baseline.json) · [Broad](controls-final.json) · [Guarded](controls-guard.json)

**Small print.** Two detection retry experiments gave 13/18 exact short notices on development scans and were dropped. The guarded build remained at 13/18 and 14/18 on the two series. It emitted one unexpected visible mark among six blank graphics in each series and returned an empty result on one notice per series. These are reasons to review very short exhibits. [First test](ink-first-attempt.json) · [Second](controls-switch.json)

**Script transitions.** An unsuccessful search in the first OCR batch previously suppressed further surveys on the raster. We allow a second unsuccessful survey and retain the ability to check an already supported script. On clean synthetic mixed-script endings this moved exact lines from 135 to 161 of 168. Character error fell from 14.39% to 3.64%. The extra 26 lines came from Greek and Russian. On a separate Arabic-only ending, 0/14 became 14/14. Faded-prefix mixed endings stayed at 164/168. Many pages share identical panels. [Before](scripts-baseline.json) · [After](scripts-guard.json)

**Five additional languages.** A 15-page transfer check covered Hindi, Tamil, Telugu, Thai and Korean. Both builds had 36/55 exact mixed endings and 68 edits in 2,038 reference characters. Both had 209 edits over 914 characters of archival material, with a large Korean contribution and uncertainty from the transcribed excerpts. The observed benefit has a limited demonstrated scope. [Source and design](../../tools/bench/comparison/TRANSFER.md) · [Before](baseline-transfer.json) · [After](guard-transfer.json)

**SoMark, DocParsingBench (2026)**, [source](https://huggingface.co/datasets/SoMarkAI/DocParsingBench), [ODC-BY](https://opendatacommons.org/licenses/by/1-0/). A deterministic 80-page English and Chinese image-only sample covers ten groups, including 24 legal and 16 finance pages. The thumbnail [overlap screen](overlap.json) found no flagged pairs against the other two suites. This cannot establish training separation. Selective with structure produced byte-identical Markdown before and after. Local diagnostics measured 82.53% normalized text similarity, 106/161 matched heading texts, 2,151/3,013 matched cell texts and 239/728 exact row signatures. Repeated cells, spanning cells and position are important for interpretation. These are local stress measures. [Method](../../tools/bench/comparison/SOMARK.md) · [Pair](external-pair-guard.json)

## Reliability and next experiments

The [Fast sweep](sweep-guard.txt) parsed 1,475 of 1,530 PDF inputs, with 3,102 parsed pages. It reported 32 locked and 23 damaged or invalid files, zero crashes and zero accounting failures. The guarded build passed 55 core tests, 56 native tests and three persistence tests locally. Rust formatting, workspace Clippy with warnings denied, six layout comparison tests and four independent scorer tests also passed. Under memory pressure during an earlier concurrent build, a native test compiler was killed and one partial synthetic scan run was interrupted deliberately. The lower-memory native test build passed, and clean reruns of the interrupted control completed. These checks leave platform CI, confidential workflows and field-level accuracy for separate validation.

Use a fresh development collection with ground-truth reading sequences, title levels and row-to-header mappings. Test order at region boundaries, table row association and heading hierarchy separately. Keep a second collection locked by originating document and template family. Require a measurement of lost correct fields as well as recovered fields. Review critical values directly against original pages. No automated edits based on benchmark IDs, answer keys or unsupported guesses.


## Measurement script maintenance

After recording the measurements, the first GitHub lint job failed. Local Ruff 0.17.8 reported 123 findings in the tools tree, including 95 in the original checkout. A separate tooling pass corrected imports, ambiguous loop bindings, length checks, XML handling and other lint findings. Rust sources, benchmark records, labels, model weights and evaluator revisions stayed frozen. Ruff passed locally. The updated tools reproduced both halves and the full ParseBench Selective plus structure scores from the same exports, using the Standard reference for identical cases. We also reran DP Fast and matched its Markdown, normalized layout, accounting, scores and paired results. The updated external scorers reproduced the SoMark, public ledger and five-language measurements. See [script provenance](REPRODUCE.md#verifying-the-recorded-scripts) for the historical runner hashes.
