# Local parsing against published predictions

**27 December 2026 · Mac mini M2, 8 GB · One parser job.** These measurements cover raw Markdown from the general parser. A client would still need to verify the original, review skipped material and qualify a disconnected installation. Neither Studio edits nor AI cleanup enter the scores.

The profiles have different uses. Fast read the 200 DP-Bench documents in 1.58 seconds using the text layer alone. Standard spent 119.28 seconds on the same set and led the Nutrient archive by 4.63 points on the holdout. On the three ParseBench tasks, the archive led on both the full set and the holdout. There is no timing measurement of a commercial service here.

## DP-Bench

The score is the mean overall score times 100. Differences and 95% intervals are in points. Each row compares the same documents with the published Nutrient predictions distributed with [opendataloader-bench](https://github.com/opendataloader-project/opendataloader-bench/tree/7af1d8f4d0c09f51ea1a5c6ba5f66e993286d109).

| Profile and split | PDFs | Librarian | Archive | Difference | Paired 95% interval |
| --- | ---: | ---: | ---: | ---: | ---: |
| Fast, all | 200 | 91.40 | 88.51 | +2.89 | +1.25 to +4.62 |
| Fast, holdout | 100 | 89.11 | 89.39 | −0.28 | −2.25 to +1.52 |
| Standard, all | 200 | 94.39 | 88.51 | +5.89 | +4.18 to +7.71 |
| Standard, holdout | 100 | 94.02 | 89.39 | +4.63 | +2.41 to +7.16 |

Fast lost on 109 of 200 individual files, tied on 13 and won on 78. The larger gains on its wins lifted the mean. Standard won on 121 files, tied on three and lost on 76. On these inputs the parsers assigned every extracted word once. That check cannot detect words that were never extracted.

### Frozen branch comparison

Both executables used the same host, document set, profile, assets and runner. Timing covers local parsing and required outputs. Score computation is separate. Fast ran twice per binary in alternating order. Standard ran once per binary. Reported times are medians of those runs. Cache state and background activity can affect the measurements.

| Profile | Build | Seconds for 200 PDFs | All | Holdout |
| --- | --- | ---: | ---: | ---: |
| Fast | [ddc5758](https://github.com/nampara-ai/librarian/commit/ddc57583a8efe34c9c6b64f7ceb1fb4736a0b253) | 3.24 | 90.39 | 89.10 |
| Fast | [73bb51e](https://github.com/nampara-ai/librarian/commit/73bb51e67c85dd9de44d9ea7621f5005487ced66) | 1.58 | 91.40 | 89.11 |
| Standard | ddc5758 | 112.02 | 94.52 | 94.27 |
| Standard | 73bb51e | 119.28 | 94.39 | 94.02 |

The Fast median fell 51.34%. Standard ran OCR on 101 pages in 73bb51e and took 7.27 seconds longer than the earlier build. Standard scored 0.25 points lower on the holdout, where 98 documents tied and each build won one. The paired 95% interval for that change spans −0.87 to +0.12 points.

## ParseBench v1

The comparator is the archived Nutrient DWS Agentic output. We evaluated both sets of predictions with the same local scorer and LLM normalization off. The metrics are content faithfulness, semantic formatting and the GriTS/TRM composite. Results cover these tasks only. The [ParseBench project](https://github.com/run-llama/ParseBench) also provides other tasks and versions.

| Task and split | Scored / inputs | Librarian | Archive | Difference | Paired 95% interval |
| --- | ---: | ---: | ---: | ---: | ---: |
| Content, all | 506 / 506 | 85.29 | 88.73 | −3.44 | −4.29 to −2.60 |
| Content, holdout | 253 / 253 | 84.64 | 89.18 | −4.54 | −5.94 to −3.29 |
| Formatting, all | 456 / 476 | 74.51 | 77.75 | −3.24 | −5.79 to −0.71 |
| Formatting, holdout | 226 / 235 | 73.87 | 79.08 | −5.22 | −9.00 to −1.47 |
| Tables, all | 503 / 503 | 82.51 | 86.13 | −3.61 | −5.83 to −1.62 |
| Tables, holdout | 292 / 292 | 79.22 | 84.77 | −5.55 | −8.24 to −3.74 |

Differences are calculated before rounding. The formatting metric was inapplicable on 20 inputs. Candidate and archive were paired on the same eligible IDs. The text tasks share input PDFs, so adding their denominators would double count documents.

- 73bb51e parsed the 507 text PDFs (509 pages) in 452.01 seconds with Standard, including 319 OCR pages. We checked the two Markdown changes from [5e01991](https://github.com/nampara-ai/librarian/commit/5e01991435a0a44d0c903a0efd57cceac7e8bd2b) against the public development PDFs. Two printed navigation buttons and a seal placeholder disappeared. Both files have widget annotations without a document form tree. Inspect the original for annotations and signatures.
- [2736051](https://github.com/nampara-ai/librarian/commit/273605169b04c8034c32787752efc32cbc5683bb) parsed the 503 table PDFs in 809.33 seconds with Standard, including 71 OCR pages. This run predates the final widget changes. The table score belongs to that commit. The grouping rule inferred 94 source groups from filenames, including groups with multiple pages.

## Repeat and interpret

Follow the [archived comparison guide](../tools/bench/comparison/README.md) with the commits in each table and the same mode, job count and flags. Use runs with 40 files per batch on ParseBench. The [aggregate record](../tools/bench/comparison/mac-2026-12-27.json) includes the build, prediction, scoring and dataset fingerprints, coverage, run times, split scores and unrounded intervals. It excludes document text, images, user paths and individual holdout results. The runner digest is from the original run. A subsequent guard rejects asymmetric eligibility for optional local `--reference` comparisons. That path was unused in the archive comparison.

Each ParseBench run used 13 batches with zero reused batches and zero retried files. Elapsed time sums the accepted batches. Intervals use 10,000 paired bootstrap draws, sampling PDFs on DP-Bench and filename-based source groups on ParseBench. Each eligible PDF contributes one observation regardless of its page count. They describe sampling variation on those sets. Repeated use of holdout aggregates is useful for detecting regressions. An independent claim about future clients needs fresh material. These results establish neither performance on a current hosted product nor suitability for legal deployment.
