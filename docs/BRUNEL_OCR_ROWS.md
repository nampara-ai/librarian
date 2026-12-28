# Brunel | Reconstructing OCR rows

The baseline is `3d8ba78` on `brunel/table-structure`. A correct link requires the value at its exact cell address, the row label and the complete path of column headings. On the last two trials, 50 fresh scans included 42 tables. Exact tables increased from 4 to 11. Correct links increased from 171 to 445 of 1,275. Incorrect links fell from 411 to 319. The parser changed nine of these 50 documents. It removed 97 incorrect links and introduced five. Both builds detected tables on six of the eight non-table controls. Treat the recovered associations as review material.

## Reader

[scan.rs](../crates/librarian-core/src/layout/tables/scan.rs) checks a single run of numeric records before the ordinary readers claim pieces of an OCR page. The reader can handle column-major OCR order, a lost horizontal rule, a wrapped row name and missing observations. It uses a median slope from long runs when available. Sorting and clustering operate on local copies of the word IDs and baselines. The source boxes, spellings, routing policy and OCR engine stay unchanged.

The candidate requires 4 to 400 numeric lines with at least two observations each, regular spacing and at least four printed column labels. Each continuation must fit exactly one adjacent record. A rule through a record, a detached sign or a plausible last sparse observation can veto the proposal. The existing column interval checks and grouped-title checks in [tiers.rs](../crates/librarian-core/src/layout/tables/tiers.rs) verify the assembled rows. The page pass respects model regions, complete grids, ambiguous grids, figures and word ownership. Ordinary readers handle a declined candidate. A recovered table uses layout evidence.

## Fresh scans

All pages in this section came from new synthetic originals. The project benchmark sets and the earlier Brunel trials were excluded. Independent agents drew the varied, financial, image-only and final sets and supplied separate answer keys. The compact development set varied rules, spacing, skew and header depth on a common design. The direct development pass used the same 24 varied page images without a hidden text layer. The other direct pass used 16 distinct image-only PDFs. Tesseract supplied the searchable layers. The image-only passes used Librarian with local Tesseract via `--ocr`. Private documents, keys and per-page outputs stay outside Git.

The first three rows of the table below were available for development. The next three were sealed until the first candidate. Aggregate results from those 80 pages informed a revision. A separate 32 pages remained sealed until that selection. A reading-order stress test on development images then motivated a correction to the tilt estimate. The correction preserved all results on those 32 pages. The last 18 tilted scans remained sealed until after the correction. Each comparison uses identical input bytes on the two sides. The counts describe these layouts. They give no estimate of production accuracy.

| Trial | Table pages | Exact tables | Correct links | Target links | New wrong links | Removed wrong links |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Compact | 24 | 9 to 18 | 1,002 to 1,566 | 2,088 | 0 | 489 |
| Varied | 24 | 4 to 11 | 417 to 841 | 1,146 | 8 | 102 |
| Direct OCR, varied copies | 24 | 5 to 11 | 393 to 686 | 1,146 | 1 | 131 |
| Mixed searchable scans | 32 | 5 to 9 | 127 to 249 | 797 | 0 | 38 |
| Ambiguous financial rows | 16 | 8 to 8 | 323 to 323 | 414 | 0 | 0 |
| Direct OCR, independent | 12 | 0 to 1 | 175 to 330 | 584 | 2 | 78 |
| Fresh searchable scans | 24 | 3 to 5 | 116 to 195 | 495 | 5 | 48 |
| Fresh tilted scans | 18 | 1 to 6 | 55 to 250 | 780 | 0 | 49 |

Exact tables require the correct dimensions, all spanning cells, and all cell text in the correct positions. The count excludes negative controls. The false-table counts on aligned non-table pages stayed at 5 of 8 mixed, 4 of 8 financial, 1 of 4 independent direct and 6 of 8 in the 32-page trial. False detections and low full-table recovery remain substantial. None of the paired readings lost an exact table, a correct link or a nonblank text match at its address. The 32-page trial recovered 105 nonblank matches and two spans. Its five new wrong links had mismatched row labels. In each case at least one expected token was absent from the saved OCR words on that page.

[table_pairs.py](../tools/bench/table_pairs.py) now records wrong links added and removed. The scorer collapses whitespace and retains case. The reference supplies the heading depth. A wrong table count yields an empty link set. A second diagnostic checks a body value when it occurs once in its column in the key and once in the same column in the reading. Each reading has its own denominator. A change in coverage can change the error count. The 32-page trial had 647 such reference positions. The baseline located 175 of those values and put 17 on the wrong row. The patch located 236 with five on a wrong row. On the 16 independent image-only pages, the corresponding counts were 341 located with 163 on a wrong row, then 412 with 93 on a wrong row.

## Selection and independent checks

An early version also split sparse rows whenever they would put numbers into two occupied amount cells. That moved 21 previously correct cells on ambiguous financial layouts. Requiring two printed row labels recovered those cells. Dropping that override entirely eliminated three new wrong links on the mixed scans while retaining all 277 link gains across the first 80 validation pages. It cost 83 potential gains on the compact development set. The selected patch leaves the ordinary continuation logic intact.

The [records projection at 1c561fb](https://github.com/nampara-ai/librarian/blob/1c561fb966a9f331f4e8a2ff8471216d0faa8fa7/crates/librarian-core/src/records.rs) selected its own heading depth and label column in a separate local driver. It received the layout without access to the answer key. The [projection check](BRUNEL_TABLES.md#downstream-check) gained 277 links on the first 80 pages and 274 on the last 50. It lost no previously correct projection on either set. On the last 50 pages the projection added five off-target tuples and removed 106. Its choices can differ from the fixed heading depth used in the table above.

The input order test used the 24 varied development pages in both OCR forms. The three separate perturbations sorted the words by left edge and then top edge, assigned every word line ID zero, or reversed the entire word list. Initially reversal changed 13 of the 48 table readings. The slope calculation now uses horizontal distance in either direction. All 144 perturbed replays retained table text, dimensions and spans. Markdown changed on nine replays. The correction preserved table results and Markdown on all 184 unperturbed readings available at selection. Replaying the 24 original native PDFs also preserved the baseline tables and Markdown.

## Remaining errors

The tilted scans contained 726 of 780 single-token numeric entries somewhere in the OCR words, using the [page-level token count](BRUNEL_TABLES.md#failure-analysis-and-integration). Exact placement improved from 95 to 281. Among unique values located in the right column, wrong rows fell from 325 of 414 to 223 of 478. Sixteen pages had one table and ten of them had a wrong row count. A candidate for the next trial is to reconstruct a separate sequence of rows for each value column and require agreement between those sequences before placing the row labels. Keep a separate set of aligned prose and form controls.

## Local checks

The unoptimized Linux x86-64 binary with debug symbols disabled grew by 101,872 bytes, from 135,503,248 to 135,605,120. The 58 core library tests passed, as did workspace formatting and Clippy on all core targets with warnings denied.

The timing probe alternated the two unoptimized `relayout` binaries on the 72 development readings after one warmup per binary. The probe includes loading the saved words and writing Markdown. Four measured runs per binary gave median process CPU times of 26.8 and 44.3 ms per page for baseline and candidate. A separate repeat with eight runs gave 17.6 and 14.8 ms. The shared machine was busy. These timings leave the speed effect unresolved.

## Integration

The branch adds original Rust code and extends the existing comparison script. It adds no model, runtime dependency or option. Use [the same comparison commands and key format](BRUNEL_TABLES.md#repeating-the-paired-check) on fresh one-page PDFs. Add `--ocr` to both CLI calls for image-only PDFs. The row check uses `header_rows`. Read `wrong_row_before` and `wrong_row_after` with their respective `located_before` and `located_after` counts. A repeated value, an omitted table or a wrong column can remove an observation from this check.

Merge previews found no conflicts with main at `71b0b25`, Kepler at `6b53850` or the records branch at `1c561fb`. Finance at `ab936c1` retains the earlier [body boundary overlap](BRUNEL_TABLES.md#finance-integration-note). A temporary build with main replayed 202 scan readings and 24 native pages with the original positioned words. It matched the standalone patch on Markdown, table dimensions, cell text and spans. No shared branch was merged.
