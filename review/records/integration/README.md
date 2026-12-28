# Financial record integration, 27 December 2026

**Recommendation.** Review the integration for a selective merge. The strongest measured change is a small, consistent improvement on ParseBench v1 tables. The fresh financial inputs show preserved performance. Keep a review step for monetary amounts, totals, printed groups and multi-line labels. The evidence does not establish unattended legal or financial use.

[Baseline 005f9d4](https://github.com/nampara-ai/librarian/commit/005f9d442774c099518e826e40a7538b14ed61c9) includes the previous ledger reader and Root through b88ff92. [Candidate 894abf5](https://github.com/nampara-ai/librarian/commit/894abf5e617a8dfbba9c434337e6d529f214159d) adds the selected changes from both Claude branches plus the independent row, period and calendar protections. Later commits contain evidence and evaluation tools. See [decisions](DECISIONS.md), the [evaluation boundary](PLAN.md) and [reproduction](REPLAY.md).

## What moved

All scores below are points out of 100. Differences use unrounded values. Both local builds ran Fast with PDFium on four logical CPUs, without OCR, structure models, online models or external command-line parsers. The comparison uses archived provider output. No Nutrient software was executed. The two suites use different comparator archives. A score difference between modes or archives cannot isolate the value of any one model.

### ParseBench v1

| Metric | Eligible | Baseline | Integrated | Change | Nutrient DWS Agentic |
| --- | ---: | ---: | ---: | ---: | ---: |
| Tables | 503 | 73.524 | 74.187 | +0.662 | 86.127 |
| Tables, reserved split | 292 | 66.863 | 67.289 | +0.426 | 84.771 |
| Formatting | 456 | 57.743 | 57.743 | 0 | 77.751 |
| Formatting, reserved split | 226 | 57.808 | 57.808 | 0 | 79.084 |
| Text content | 506 | 74.126 | 74.126 | 0 | 88.726 |
| Text content, reserved split | 253 | 74.230 | 74.230 | 0 | 89.175 |

The evaluator identified 25 changed table predictions. All 16 changed development predictions and all nine changed reserved predictions scored higher on the composite measure. This is a count of PDFs. Multiple pages can come from the same source document. The remaining 478 files and the entire 507-file text set were byte-identical in Markdown. The formatting group excludes 20 inapplicable inputs. Text and formatting share PDFs. Both builds recorded zero missing or duplicate extracted words, zero failed documents and zero retries across 406,497 extracted words. A scan without a usable text layer can produce no words in Fast. Accounting checks cannot detect that omission.

The integrated table score is 83.732 on development and 67.289 on the reserved split. [Galileo's follow-up](https://github.com/nampara-ai/librarian/commit/50445e7f8e8527c0923d8937ad4cee34946b254f) independently reports a large split gap in an earlier implementation. That history makes these reused splits useful regression measures. The current change set used generated controls for development and no individual reserved examples. Evidence about generalization comes separately from the external trials below.

[ParseBench digests, coverage, full baseline and incremental scores](results/parsebench.json). The candidate score is computed from the complete reference totals and paired re-evaluation of every changed Markdown output. LLM normalization was off. The archive confidence intervals in the JSON apply to the baseline pair.

### OpenDataLoader DP-Bench

| Metric | Eligible | Baseline | Integrated | Change | Archived Nutrient |
| --- | ---: | ---: | ---: | ---: | ---: |
| Overall | 200 | 91.399 | 91.405 | +0.006 | 88.507 |
| Reading order | 200 | 93.526 | 93.536 | +0.010 | 92.501 |
| Tables | 42 | 84.116 | 84.129 | +0.014 | 70.805 |
| Headings | 107 | 87.548 | 87.557 | +0.009 | 81.902 |
| Overall, even IDs | 100 | 89.112 | 89.124 | +0.012 | 89.390 |
| Reading order, even IDs | 100 | 92.943 | 92.963 | +0.020 | 92.722 |
| Tables, even IDs | 25 | 74.547 | 74.570 | +0.023 | 70.151 |
| Headings, even IDs | 44 | 81.750 | 81.773 | +0.022 | 84.827 |

One PDF improved overall, one regressed and 198 tied. Tables also had one gain and one loss. The paired 95% interval for the change in overall score spans roughly -0.007 to +0.024 points. The integrated build's overall lead over the archive is 2.898 points across all 200. On the 100 even IDs it trails by 0.266 points, with a paired 95% interval from -2.23 to +1.55. Development tables score 98.187. Treat the full-sample result cautiously.

The [first four pairs](results/dp-concurrent.json) overlapped scoring work on other cores. Median wall time increased from 3.980 to 4.535 seconds. A [second four-pair replay](results/dp-isolated.json) ran after that work completed. The medians were 2.312 and 2.300 seconds for all 200 PDFs, about 87 pages per second for the candidate. The descriptive relative interval spans -12.8% to +17.9%. The isolated trial resolves no clear speed change. It cannot guarantee equal cost under load. The scores and fingerprints repeated across both trials. The timing host was a Linux Xeon Platinum 8573C with CPU affinity limited to four logical processors. A low-end laptop needs a separate run.

The [records audit](results/dp-records.json) checked both readers against the same integrated layouts from all 200 PDFs. It verified 54 tables and 1,656 cells. The benchmark above independently parsed the PDFs with each binary.

## Transfer to new sources

* [Twenty additional SEC issuers](external/TRANSFER_2021.md). These 2021 annual reports have no CIK overlap with the previous 108. Both readers recovered exactly the same 25,563 of 26,191 selected workbook occurrences (97.60%), including 16,681 of 17,015 repeated-key occurrences. The 628 misses comprise 605 cases without a confirmed label or heading and 23 without one unambiguous figure. Eighteen files contain a Workiva marker. Results primarily test new issuers and periods within familiar templates.
* On 510 supplied HTML table regions from 19 eligible filings, both readers matched the same 9,191 of 10,429 logical fields (88.13%). TableXtract matched 6,729 (64.52%). The difference is field-weighted. Librarian led on eight issuers, tied on two and trailed on nine. The advantage was concentrated in larger schedules reported in millions. The test gives both tools the correct regions. It measures field recovery with those boundaries supplied. Inspect totals separately. Of 266 arithmetic checks, 51 returned nonzero residuals.
* [Four preselected government pages](results/public.json). Both builds placed and linked the same 88 of 94 financial relations from 64 rows. Ohio and the two US Treasury pages accounted for 82 of 82. The ACT court schedule gave 6 of 12. A post-run diagnostic found that all three wrapped labels lost their full description in the selected cell. Each affected two fees. The [replay](../../../tools/bench/record_public_grid/replay.py) includes the diagnostic.
* [A separate grouped-table challenge](kerala/README.md) selected after the freeze. Both builds collapsed the four parent/stub labels on a Kerala education report and returned 17 rows in place of the printed 16. Only four of 121 exact cell tuples matched. All 111 body and total cells matched one row lower in a post-run diagnostic. The four exact matches remain the score. The test used a single visually selected page. Its primary value is the failure mechanism.

## Controls and compatibility

* [64 generated ruled PDFs](results/grid.json). Exact signed amount, physical address, account and complete heading path increased from 1,153 to 2,702 of 2,934. Both builds had 2,702 correctly addressed amounts. The additional benefit came from restoring heading context. Correct merged spans rose from 43 to 151 of 168. The reader ceased treating 50 printed years as amounts. Short inset strokes still caused 232 conflicting placements across five pages. The exact grid check also counts extra empty cells, so the eight sparse controls have zero exact grids despite complete amount links. These are development controls.
* [97 cross-format documents](results/dates.json). On 57 valid date cases, fully supported fields rose from 192 to 216 of 228. The gains occurred in HTML with full localized month names or dotted numeric dates. Four HTML probes with impossible or potentially identical dates lost unsupported header inferences. Among the 24 adversarial date documents, six abstained, nine flagged possible aliases, six flagged invalid dates and three flagged identical paths. A separate calendar check matched 450,594 generated expectations against Python's Gregorian date calculation.
* [Earlier financial trials](results/prior.json). The two readers matched the same 104,417 of 112,529 and 21,411 of 23,897 exact workbook occurrences. They supported the same 38,684 of 40,978 jointly checked HTML fields. These are retained regressions on shared prior layouts.
* [Earlier PDF controls](results/panels.json). Both parser builds independently regenerated all seven synthetic splits and the public split. All paired counts were identical. The 279 synthetic pages include 117 earlier reserved and open controls on which 843 of 1,106 eligible links were correct with zero wrong eligible links. Coverage remains incomplete.
* [Portable records](results/portable.json). The native and WebAssembly readers agreed on all 446 layouts, 451 tables and 15,292 cells. They checked optional band reports on 349 PDFs and rejected stale digests on all 446 layouts. This tests records over the same inputs. Browser PDF parsing and speed are separate questions.

## Build and operational limits

Rust 1.96.0, workspace formatting, Clippy with warnings denied, all 142 workspace tests, tool lint, the Linux release CLI and the Node WebAssembly binding completed locally. The build used no changes to the production dependency list in the selective integration. See [build and stress receipts](results/checks.json).

In the initial concurrent sweep one 352-page PDF exceeded the 60-second file timeout on the baseline. The same 1,530 files ran again on the two builds sequentially with the original timeout and four logical CPUs. Both completed in 64 seconds each, with 1,472 documents parsed, 3,099 pages and 58 refusals. The refusals comprised 32 password-protected files, 23 damaged or non-PDF inputs, two PDFium errors and one incomplete annotation check. No timeouts, crashes or accounting failures appeared in the isolated runs. The concurrent incident remains relevant to deployments where other heavy jobs can compete for CPU and memory.

The default comparison covers Fast. An exploratory Standard run on the baseline was stopped in the first 40-file ParseBench table batch. It was running alongside compilation, OCR, the stress sweep and scoring. The model inventory verified. The run supplied no complete Standard comparison. Earlier OCR numbers refer to other builds. The hands-on desktop client, model-enabled throughput, large concurrent deployments and actual firm material require separate verification.

## Engineering follow-up

The remaining problems involve the connection between printed structure and financial meaning. A complete review surface needs to show the amount, sign, row label, column ancestry and source position together. Start the next independent trial with documents selected before implementation from different publishing tools. Include wrapped descriptions, segmented strokes and negative amounts. Retain the Kerala sample and ACT schedule as known failures. Prepare fresh checks before estimating gains from fixes to either family.
