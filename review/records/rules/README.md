# Native table reconstruction and financial ownership

The guarded build improves ParseBench v1 tables by 0.300 points overall and 0.492 on the reused reserved split. Seven table PDFs regressed. DP-Bench, text content and formatting held steady. The three independent ownership studies in [the transfer report](TRANSFER.md) found no gain in strict ownership. Keep financial review in place.

## Changes under test

The [combined baseline](https://github.com/nampara-ai/librarian/commit/b102c50b6173fb50aba2f8d4935c11b5453d38bd) brings Root through 9c409af into the [prior integration](../integration/README.md) with both Claude contributions. The [first change](https://github.com/nampara-ai/librarian/commit/0adb5c4dcd8d75c60863c7239e081daab669fdd4) reads separate thin rules painted together, reconciles competing row edges, recognizes a painted spanning header and joins certain wrapped price descriptions. It lost 26 links on two development ledgers. The [guarded build](https://github.com/nampara-ai/librarian/commit/d1bbdc9e8d392a05b7deed305ebca50c1103db3b) requires independent horizontal support on both sides of a suspected duplicate boundary. It recovered all 26 links and retained the same Markdown as the first change across all 1,010 ParseBench files.

[Plan](PLAN.md) · [Implementation and limits](IMPLEMENTATION.md) · [Reproduction](REPLAY.md) · [First trial including regressions](results/first) · [Final results](results)

## Regression suites

All numbers below are points out of 100. Both builds used Fast with PDFium, native text and geometry on four logical CPUs, with OCR and optional models off. Competitor columns use two distinct archives. No vendor software ran during this comparison. These repeatedly tested splits measure regression. [Galileo's finding](https://github.com/nampara-ai/librarian/commit/50445e7f8e8527c0923d8937ad4cee34946b254f) about development and reserved performance still applies.

### ParseBench v1

| Metric | Eligible | Combined baseline | Guarded | Change | Archived Nutrient DWS Agentic |
|---|---:|---:|---:|---:|---:|
| Table | 503 | 74.187 | 74.486 | +0.300 | 86.127 |
| Table, reserved | 292 | 67.289 | 67.781 | +0.492 | 84.771 |
| Formatting | 456 | 57.743 | 57.743 | 0 | 77.751 |
| Formatting, reserved | 226 | 57.808 | 57.808 | 0 | 79.084 |
| Text | 506 | 74.126 | 74.126 | 0 | 88.726 |
| Text, reserved | 253 | 74.230 | 74.230 | 0 | 89.175 |

Development table scores moved from 83.732 to 83.766 on 211 PDFs. One changed and improved. Of the 27 changed reserved table PDFs, 19 gained, seven lost and one tied. Differences use unrounded scores. Each build parsed all 503 table and 507 text PDFs. The official scorer reevaluated both sides of all changed Markdown outputs using verified totals for identical outputs. Text and formatting share files and have different eligibility rules. No retry, failed document, duplicated word or unassigned word appeared in these runs. Word accounting measures extracted tokens. Fast can still miss image-only text.

[Inputs, accounting and paired scores](results/parsebench.json) · [Prior archives and comparator details](../integration/results/parsebench.json)

### DP-Bench

Both local executables produced identical Markdown and layout digests after excluding timing. The table score includes 17 development and 25 reserved inputs. Heading counts are 63 and 44.

| Metric | Eligible | Fast, development | Fast, reserved | Nutrient, reserved | Fast, all | Nutrient, all |
|---|---:|---:|---:|---:|---:|---:|
| Overall | 200 | 93.686 | 89.124 | 89.390 | 91.405 | 88.507 |
| Reading order | 200 | 94.110 | 92.963 | 92.722 | 93.536 | 92.501 |
| Tables | 42 | 98.187 | 74.570 | 70.151 | 84.129 | 70.805 |
| Headings | 107 | 91.597 | 81.773 | 84.827 | 87.557 | 81.902 |

Fast leads the archived overall score by 2.898 points on all pages and trails by 0.266 on the reserved half. The [records audit](results/dp-records.json) verified both readers on the same 200 layouts, including 54 tables, 1,656 cells and 4,379 source word links. This verifies internal references. The ownership tests below check whether a figure belongs to the right source row and heading.

## Development controls

* [64 printed grids](results/grid.json) improved from 2,702 to 2,934 of 2,934 linked amounts. All 232 conflicting placements cleared. Correct spans rose from 151 to 168 of 168. Five extra spans disappeared. Exact grids rose from 51 to 56. Eight sparse grids still differ in empty cells.
* [Four public pages](results/public.json) improved from 88 to 94 of 94 linked facts. All six additions came from the ACT fee descriptions. [Kerala page 38](results/kerala.json) rose from four to 121 of 121 exact cells. Restoring the header corrected the row coordinates of most cells at once. A strict match requires the position, text, header status and both spans.
* [Earlier panels](results/panels.json) matched all pre-change counts after the guard. The suite includes 279 synthetic PDFs and a public split. The [first attempt](results/first/panels.json) documents the losses on the sparse ledgers.

## Financial and numerical transfer

The strongest evidence about risk comes from publisher material. Across 15 Federal Reserve releases, both builds found 497 complete numeric row tails out of 771. They exported 201 exact row, period and signed-value links out of 6,137 eligible keys. They left 5,936 keys unassigned. Verification of the 201 matched keys leaves 13 other emitted figures outside that test. No complete projected row matched all the ordered values in the strict 761-row check. H.8 and G.19 supplied zero figures through the existing financial projection.

The first independent synthetic study measured 5,676 exact assignments of 7,208 repeated targets, with 828 ownership conflicts. The second study used a new drawing program after the correction. All three versions matched 2,128 of 2,944 targets across 54 partial-rule controls. That leaves 40 conflicting owners, 440 incomplete and 336 omitted. Of the 1,776 emitted figures on tables with empty review arrays in this second study, all were exact. Multiple encodings of one design are correlated. The [transfer report](TRANSFER.md) gives the source protocols, full counts and limitations.

A separate [read-only measurement experiment](OBSERVATIONS.md) preserves arbitrary displayed decimal scales with their source coordinates. Its exploratory replay added 104 exact G.19 observations. A [subsequent prospective test](../../../tools/bench/record_quantity_transfer/TRANSFER_RESULTS.md) exercised the combined research reader on the same underlying 634 measurement targets in HTML and native PDF. It added 264 exact measurements to the 370 matched by the baseline per format, with no new false positives. The 64 existing false positives came from category codes. Combined precision was 90.83%. The experiment used the combined baseline, and ships no CLI changes.

## Review and silent errors

On the new 39-page trial, 104 wrong ownership links passed both a table-only hold and a whole-page warning hold. An experimental header-geometry check caught all 104 on its development example at the cost of 48 correct figures. On two further studies it caught zero additional conflicts and left 192 incomplete heading paths outside review. Existing warnings would hold every emitted Federal Reserve figure. [Review study, receipts and reproduction](REVIEW.md).

## Timing and verification

The [initial four alternating DP pairs](results/dp.json) gave median elapsed times of 4.141 and 4.482 seconds per 200 inputs, an 8.23% increase. A [separate eight-pair repeat](results/dp-repeat.json) gave 6.184 and 6.875 seconds, an 11.18% increase. The median within-pair elapsed ratio across all twelve was 1.041. Six pairs were slower with the guarded build. Nine consumed more CPU, and the median within-pair CPU ratio was 1.046. Both session-level descriptive timing intervals include parity. The shared Xeon host varied substantially. Treat the possible overhead as open.

The original hostile-file sweeps used one parser process per input, four workers and a 60-second deadline. Both builds parsed 1,472 files covering 3,099 pages and refused 58. The refusal counts were 32 password-protected, 23 damaged or invalid, two PDFium errors and one incomplete annotation check. Both sweeps recorded zero worker stops, crashes, accounting faults or timeouts. One complete run per build took 120 and 140 seconds respectively. [Checks and engine hashes](results/checks.json).

Local verification passed 146 Rust tests, strict Clippy, formatting, Ruff and ten Python checks. [Native and WebAssembly results](results/portable.json) agreed on 447 layouts, 452 tables and 15,367 cells. Both readers rejected a mismatched layout fingerprint in every case. The comparison used Node and the same layout inputs.

A [paired replay](results/paired.json) ran each of the 1,530 files back to back, reversing build order on alternate inputs sorted by digest. Every status and page count matched. The two builds consumed 389.18 and 386.79 child CPU seconds across the corpus, down 0.61%. Summed call duration fell 0.42%. Median elapsed time per call moved from 140.5 to 141.0 ms. The 95th percentile moved from 614.6 to 642.8 ms, up 4.58%. Run order mattered. CPU use fell 3.24% with the baseline first and rose 2.29% with the guarded build first, on different groups of PDFs. This replay did not reproduce the earlier whole-sweep slowdown. The upper tail and DP-Bench timings warrant another measurement on the target device.

## Concurrent work

The [Root schedule pilot](JOINT.md) brought his later five Rust files into a separate build. All 402 earlier table projections matched. A targeted consecutive-statement control produced 72 additional exact links with zero prior exact links lost. The main comparison above retains its frozen reader.

The [digit recovery experiment](FONTS.md) tested Kepler's PDF font mapping on financial amounts. A final dictionary entry could disable a probe. Correcting the token boundary and handling standard Latin fonts recovered 108 conflicting amounts in 30 generated budget PDFs. The next experiment used the explicitly declared base encoding for omitted decimal names. It recovered all 363 conflicting amounts in a new panel of 30 generated fare statements. All 477 unaffected amounts stayed correct. The reader marked each intervention at word level. The table review list stayed empty on all 18 affected statements. This is a concrete review gap for financial exports.

The [assembly script](../../../tools/bench/record_review/assemble.sh) builds separate source trees for inspection. The optional trials leave the default native code unchanged. The two code paths have different levels of validation. The guarded parser remains the reference for the ParseBench, timing and stress results above.

A [separate optical check](FONTS.md#independent-optical-check-on-the-same-inputs) with Kepler 79d8dc2 returned 486 correct suggestions for 597 wrong digits and challenged 100 sound digits. Every false alarm in this panel was a proposed change from 1 to 2 on one Courier-BoldOblique design. The report includes the single-file reproducer and a second complete replay by font.
