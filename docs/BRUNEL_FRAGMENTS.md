# Brunel | Amounts split across OCR words

Across 94 fresh synthetic validation pages, correct links rose from 691 to 743 of 2,734. All 52 gains came from three pages. Zero correct links were lost. The parser added six incorrect links and removed eight. Exact tables rose from five to six of 77. All 17 controls stayed clear. The baseline for every comparison is `a90d35a` on `brunel/table-structure`.

## How the reader decides

The [column reader](../crates/librarian-core/src/layout/tables/scan/votes.rs) measures the grid from recurring numeric words. After those words agree on the rows, the [amount check](../crates/librarian-core/src/layout/tables/scan/votes/amounts.rs) can attach a sign, currency symbol, parenthesis, separator or percent sign. The scan reader uses the existing OCR result. There is no additional model, OCR call, dependency or command-line option.

1. Require one row within 0.30 of the measured row spacing and a single compatible column. Measure the column from the printed heading and the repeated values. Reject a mark at a disputed boundary. A lone dash can fill a blank field near its column.
2. Check horizontal rules through the entire row, including the fragments. Project the row center to the mark to check short local rules. Check vertical and horizontal separators between adjacent pieces.
3. Keep up to six pieces per field in horizontal order. Require close neighbors and a complete spelling. Reject adjacent digit runs, duplicate signs and unbalanced parentheses. Permit overlap at a parenthesis when the sequence balances. Check the rendered cell against the ordered OCR words after removing whitespace. Keep the original characters, coordinates and word IDs.
4. In a table with split amounts, a digit-only word in the row label needs a nearby alphabetic word on that line. A sparse numeric or symbolic line just below the last row can veto the table.

These checks apply to this reconstruction path. Other table readers can still emit a result after it declines a page. Verify signs and digits against the page before relying on a figure.

## Method

Separate agents generated original synthetic scans and answer keys. Development used 20 schedules twice, with searchable text and as image-only PDFs from the same pixels. Two agents supplied three blind panels. A fourth agent supplied a new panel after a code review found a standalone dash could cross a horizontal rule. A unit test reproduced the fault. The correction changed none of the first 110 PDF readings or 108 additional geometry probes. The updated parser was frozen before scoring the fourth panel. The validation analyses use aggregates. All panels are included. The experiment used zero benchmark inputs or earlier trial documents. The PDFs, answer keys and individual readings stay outside Git.

Use the [paired check](BRUNEL_TABLES.md#repeating-the-paired-check) on two directories of `parse --words` output. Run with `--ocr` on the image-only inputs. A correct link requires the cell address, printed row label, complete heading path and value. The check uses the supplied header depth, collapses whitespace runs and preserves case and punctuation. A wrong table count contributes zero predicted links. An exact table requires every dimension, cell and span. Exact table counts exclude controls.

## First blind trial

| Panel | Tables | Controls | Correct before | Correct after | Target links | New wrong | Removed wrong |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Searchable scans | 26 | 6 | 174 | 209 | 1,039 | 1 | 7 |
| Image-only scans | 19 | 5 | 124 | 139 | 450 | 5 | 0 |
| Crowded and ambiguous fields | 12 | 2 | 3 | 3 | 522 | 0 | 0 |
| Total | 57 | 13 | 301 | 351 | 2,011 | 6 | 7 |

Only one searchable and one image-only page changed. All 13 controls stayed clear. The number of pages with the expected table count rose from 65 to 66. Wrong links went from 548 to 547. Five new errors differed in spacing and one differed in dash glyph. All six had the correct row label and heading at their addresses. The strict totals retain all six errors.

Of 616 unique values found in the same column in both readings and the key, 16 moved to the correct row and zero moved off it. Correct nonblank cells rose from 588 to 663 of 2,840. Comparing multisets of label, heading and value without addresses also gave 50 gains and zero losses. The records projection at `1c561fb` recovered the same 50 links. Its own heading inference gave 308 to 358 exact links, six added errors and 24 removed errors.

The [paired scorer](../tools/bench/table_pairs.py) now compares sign characters, order and position, including parentheses. It requires a digit and the same cell address, digits, separators and currency or percent symbol after stripping spaces and signs. It counts new errors separately from regressions on paired readings. There were nine sign disagreements among 362 comparable values before and nine among 417 after. There were zero new disagreements. The separate dash glyph error above fell outside the numeric comparison.

## Independent follow-up

The fourth panel comprised 20 image-only tables and four prose controls. It added two correct links on a single page, from 390 to 392 of 723. Wrong links fell from 133 to 132, with zero new errors. Exact tables rose from three to four. All four controls stayed clear. There were three sign disagreements among 382 comparable values before and three among 384 after.

Across all four panels, 16 of 1,036 paired values moved to the right row. Zero moved off it. The number of comparable sign readings rose from 744 to 801, with 12 errors in each build and zero new errors. These figures describe the printed characters. They cannot certify the meaning of a dash or the transcription of a changed magnitude.

## Where the first trial stalled

Of 1,660 missed links, 131 occurred on pages with an incorrect table count. Another 1,313 were in single tables with wrong dimensions. Row count alone differed for 461, column count alone for 110 and both for 742. On grids with the correct dimensions, 56 missed links had the correct value at the address, 45 had the right label and heading with a wrong value and 115 had missing or multiple errors.

A character inventory gives a limit on rearranging saved words. Count each nonspace character across the expected table and subtract its count across the entire OCR page. In 45 of 57 tables at least one required character was in short supply. In 22 tables at least one decimal digit was in short supply. The page count includes unrelated text, so passing this check gives no guarantee that the right words exist.

Tracing the baseline column pass associated 687 misses with 19 pages that stopped at row agreement and 471 with 15 that stopped at the heading check. This identifies the first obstacle on each page. The number recoverable at either step remains unknown.

The fourth panel showed a similar pattern. Of 331 missed links, 230 occurred in single tables with wrong dimensions. In 13 of its 20 tables, at least one required digit was in short supply. Across both blind trials, 1,543 of 1,991 missed links occurred in single tables with wrong dimensions and 35 of 77 pages with tables had a digit shortage. These two populations can overlap.

## Development and safety checks

Correct links on the 40 development readings rose from 1,005 to 1,262 of 1,826. No correct link was lost. The parser removed 85 wrong links and added 44, including 20 spacing errors, 17 dash differences and seven with a wrong heading. There were 29 row repairs and zero regressions among 1,114 paired values. The sign check found 47 errors among 1,155 comparable entries before and 59 among 1,422 after. The 12 additional disagreements were dash glyph differences on newly comparable values. There were zero paired sign regressions.

An independent set of positioned words tested 18 clear cases and 90 conflicts. The clear cases went from 17 to 18 correct tables after ignoring spaces. Every conflict gave the same parsed document as the baseline. The conflicts covered an ambiguous sign, a horizontal rule, a vertical rule, two signs and an unmatched opening parenthesis. Existing fallback readers still combined the mark with a number in all 36 separator cases. Two vertical cases placed it at the wrong address. A follow-up should check the final emitted cell against the original rules across all readers.

## Engineering checks

The full CLI processed 110 readings on the first revision and the 24 additional scans on the corrected revision. The corrected layout replay matched the CLI across all 134 for cell text, addresses, dimensions, spans, ordered word IDs and Markdown. All 11,133 source words passed accounting. Page data and fonts matched the baseline. Reversing the comparison exchanged paired gains and losses. The records projection carried all 52 blind gains through to the output, from 698 to 750 correct links. It removed 25 incorrect links and added six.

The core library passed 60 tests. Workspace formatting, Clippy on all core targets with warnings denied and Ruff checks passed. The unoptimized Linux x86-64 CLI with debug symbols disabled grew by 81,120 bytes, from 135,844,536 to 135,925,656.

Reversing the OCR word list and sorting by horizontal position gave 80 development replays per build. All kept the same table dimensions, spans, cell text and source words per cell when comparing by text and coordinates. The order of source words inside a cell changed on nine baseline replays and five revised replays. Markdown changed on four baseline replays and two revised replays.

Two sets of alternating timings used all 40 development readings with a warmup before each set. Across the 20 measured runs per build, median process CPU time per page was 14.7 ms before and 16.7 ms after. The median paired ratio was 0.98. The revised build took longer in nine pairs. Runs ranged from 9.8 to 58.9 ms per page on the shared host. These timings include loading saved word data, reconstruction and writing Markdown. The speed effect remains unresolved.

## Integration

A temporary build combining the revision with main at `86d5a88` replayed all 134 PDF readings. It matched the standalone build on Markdown, table dimensions, spans and text. Git merge previews were clean with main, the glyph evidence branch at `30d611f` and Kepler at `8a25fff`. The existing [Finance overlap](BRUNEL_TABLES.md#finance-integration-note) in `reconstruct.rs` persists at `3ab3688`. The previews with Tesla at `9c753f5` and Galileo at `84e4e6d` also have conflicts. No shared branch was merged.
