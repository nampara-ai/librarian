# Brunel | Independent OCR columns

On 82 fresh synthetic validation scans, the parser recovered 68 additional correct links and lost zero. The gains came from three searchable PDFs. One additional table matched in full. The new reading introduced three incorrect values. Nine of 18 controls still produced false tables. The baseline was `ebdfe1a` on `brunel/table-structure`.

## How it works

[The scan reader](../crates/librarian-core/src/layout/tables/scan.rs) tries [the column pass](../crates/librarian-core/src/layout/tables/scan/votes.rs) when line reconstruction declines a page. It uses positioned OCR words. It adds no model, dependency, OCR call or command-line option.

1. Separate recurring numeric columns at gaps in the horizontal extents of the words. Estimate the typical distance between rows within each column. Nearby pairs in neighboring columns estimate the slope. Use corrected heights for grouping and retain the original boxes.
2. Require at least two different columns to support each row. Reject duplicate votes from one column and cuts that give a different grouping when read from the bottom. Each column needs at least four observations and coverage of at least half the rows. Each adjacent pair must occur together twice.
3. Require a printed stub heading and one name per value column. Check the gaps and alignment against the numeric observations. Leave a missing amount at its address. An alphanumeric OCR word can occupy an established empty slot if it overlaps one column and has a clear row. This preserves readings such as `B7` with their source word IDs.
4. Attach the label to a unique nearby row. Check horizontal overlap across wrapped lines and respect separators. A detached sign, a possible final sparse observation or a conflict with another table can veto the proposal. The page pass enforces complete word ownership inside the table and retains the existing grid and figure checks.

The output carries layout evidence. The source may still have a dropped digit, a missing decimal point or an incorrect label. Check the scan before using a figure.

## Independent trials

Four agents created fresh originals and separate answer keys. Development used 24 designs twice, once with Tesseract text and once with identical pixels in image-only PDFs. The other three agents supplied the validation panels. The parser was frozen before scoring those panels. Validation was inspected in aggregate. The extra panel was requested after the freeze. All panels are included. The experiment excluded existing benchmark pages and all earlier trial pages. The private scans, keys and individual outputs stay outside Git.

Each link requires the exact cell address, row label, complete column heading path and value. The check collapses whitespace and keeps case and punctuation. A wrong table count yields an empty prediction set. An exact table requires every cell, span and dimension. Exact table counts below exclude controls.

| Panel | Tables | Controls | Exact tables | Correct links | Target links | Wrong links added | Wrong links removed |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Development, searchable | 24 | 0 | 0 to 3 | 16 to 222 | 1,076 | 11 | 101 |
| Development, same pixels via local OCR | 24 | 0 | 3 to 8 | 153 to 661 | 1,076 | 10 | 245 |
| Validation, searchable | 32 | 8 | 5 to 6 | 267 to 335 | 820 | 3 | 19 |
| Validation, local OCR | 20 | 6 | 10 to 10 | 356 to 356 | 598 | 0 | 0 |
| Validation, extra searchable | 12 | 4 | 1 to 1 | 182 to 182 | 558 | 0 | 0 |

Across the 64 validation tables, correct links increased from 805 to 873 of 1,976. Wrong links fell from 435 to 419. Exact tables increased from 16 to 17. All three new errors had the expected label and heading path. Two lacked an expected token anywhere in the original OCR words. False detections stayed at 6 of 8, 1 of 6 and 2 of 4 controls respectively. No panel lost an exact table, a correct link or a matching nonblank cell at its address.

Two further checks used the same readings. Counting label, heading path and value together as a multiset without addresses gave 877 to 945 correct validation matches. The records projection at `1c561fb` inferred its own header depth and recovered 806 to 874 correct links. Both checks retained the 68 gains and lost zero. A small number of changed pages limits what these totals can predict for another collection.

## Measuring row placement

Use [the paired commands and key format](BRUNEL_TABLES.md#repeating-the-paired-check) with `header_rows`. For image-only pages add `--ocr` to both CLI invocations. [The scoring script](../tools/bench/table_pairs.py) checks document digests, word accounting and cell coverage.

The script counts a paired value when its spelling appears exactly once in the same body column in the key and both readings. A repair moves it from a wrong row to its reference row. A regression moves it away from its reference row. Omission earns zero repairs. The fields are `paired_values`, `row_repairs` and `row_regressions`. Keep the separate located counts because the paired check excludes newly found and lost values. The fields `new_false_tables` and `removed_false_tables` track changes on individual control pages.

| Panel | Paired values | Repairs | Regressions | Wrong row among located values, before | Wrong row among located values, after |
| --- | ---: | ---: | ---: | ---: | ---: |
| Development, searchable | 585 | 115 | 0 | 527 of 585 | 412 of 666 |
| Development, same pixels via local OCR | 519 | 295 | 0 | 341 of 519 | 46 of 663 |
| Validation, searchable | 387 | 24 | 0 | 116 of 387 | 92 of 429 |
| Validation, local OCR | 408 | 0 | 0 | 32 of 408 | 32 of 408 |
| Validation, extra searchable | 297 | 0 | 0 | 97 of 297 | 97 of 297 |

## Where recovery stopped

A temporary diagnostic build counted the first failed check on each page. The column pass supplied four validation tables containing 99 target links. Correct links on those pages increased from 27 to 95. The earlier line pass supplied 14 tables with 394 of 419 correct links. A failed check leaves the page to other readers, which can still recover links.

On 19 table pages the new reader found rows, names and columns, then declined while assigning the remaining words. The other readers recovered 143 of 675 links on these pages. This group accounts for 532 of 1,103 missed validation links. On 15 of those pages the first rejected word contained punctuation or a symbol. The remaining four stopped at a numeric or placeholder token in the stub, an ambiguous row or an isolated numeric value. The ten pages that failed the heading check accounted for a further 191 missed links. These are counts by first failure. A page can have multiple problems.

Of the 15 punctuation or symbol cases, seven pointed at an occupied cell, five lacked a unique matching column and three fit an open slot. The first two groups contained 313 of the 443 missed links on those pages. A useful next trial would test whether adjacent OCR fragments belong to a single printed amount. Require physical boundaries or independent ink evidence, preserve the words and their indices, and count wrong sign assignments separately. Use fresh pages for that trial.

## Can a second reading verify an amount?

An offline experiment checked the 735 new development links against the other OCR reading of the same pixels. We compared exact spellings for single-word values with a unique partner in both directions and overlap of at least half the smaller box area. Fourteen disagreed and eight of those values were wrong. Of 628 agreements, three values were wrong. Another 93 lacked an unambiguous match, including four wrong values. These counts include both directions on paired images.

On the 26 image-only validation pages, a separate Tesseract pass at 240 dpi with page segmentation mode 6 checked all 438 predicted links. It disagreed once and the primary reading was correct. Of 308 agreements, 64 failed the strict link check. The other 129 had no unique comparison. Every one of the 356 readings with a matching address, stub and heading path had the correct value on this panel. This panel therefore provides no estimate of recall for isolated transcription errors. The experiment gives no basis for automatic correction.

## Engineering checks

The full CLI matched the frozen layout replay on all 130 readings for table dimensions, spans, cell text and Markdown. The two builds produced identical input words, boxes and font records. All 10,702 words passed accounting, including 6,102 on validation pages. Reversing the scoring order exchanged the repair and regression counts.

The 59 core library tests, workspace formatting and Clippy on all core targets with warnings denied passed. The unoptimized Linux x86-64 CLI with debug symbols disabled grew by 239,416 bytes, from 135,605,120 to 135,844,536. Four alternating runs of the development readings after warmup gave median process CPU times of 42.7 and 26.2 ms per page for the two unoptimized layout binaries. Individual runs ranged from 13.9 to 60.8 ms per page. They include loading saved words and writing Markdown. The shared machine leaves the speed effect unresolved.

Reversing the word list and ordering it by horizontal position gave 96 development replays. None changed table dimensions, spans or cell text. Surrounding Markdown changed in 24 replays. In 84 additional development replays, a detached minus sign was inserted beside one amount per affected column. The two builds produced identical output on every altered input. This checks fallback behavior. The existing parser still controls how the sign appears.

A separate layout stress test generated 100 sets of word boxes with four to nine numeric columns, eight to 24 records, one rotating hole per row and one alphanumeric substitution per table. It shuffled the words and perturbed their positions at slopes between -0.035 and 0.035. Exact tables increased from zero to 84. A 400-row example with 12 value columns and 4,813 words also matched in full on the new build. These inputs targeted the algorithm directly. They contain no scan or OCR stage and are excluded from the validation totals.

## Integration

A temporary build combining the parser with main at `71b0b25` replayed all 130 readings. It matched the standalone parser on Markdown, table dimensions, cell text and spans. Merge previews were clean with main, Kepler at `600a586` and the records branch at `1c561fb`. The [Finance overlap](BRUNEL_TABLES.md#finance-integration-note) at `ab936c1` remains in `reconstruct.rs`. Tesla at `9c753f5` has the same 29 conflicting paths as before this patch. No shared branch was merged.
