# Replication on Canadian income and sales schedules

This prospective test measures exact signed assignments on another publisher's documents. The original PDFs and the companion HTML tables are separate publication formats for the same underlying observations. This is a test of document interpretation. It gives no evidence about the underlying economic estimates or accuracy on scanned documents.

## Sources and selection

Adapted from Statistics Canada, The Daily, Canadian Income Survey 2022, Farm income 2023 and 2024, and Retail trade July, September, October and November 2024 and June 2025. This does not constitute an endorsement by Statistics Canada of this product.

See the [Statistics Canada Open Licence](https://www.statcan.gc.ca/en/terms-conditions/open-licence). Retain this source credit for derived work. Keep the source files and record outputs in private storage. The repository contains scripts, fingerprints and aggregate diagnostics.

The preparer inspected publication formats and chose eight complete release and table groups with one numbered schedule per selected page and a separately addressable HTML table. Selection used the source material alone. The panel excludes an earlier Income Survey with two schedules on one page and an earlier Retail trade release with a split first table. The panel is a convenience sample. Retail dominates it, and all five retail releases use related templates. The release is the appropriate unit of dependence.

| Publication | Release date | Selected tables | PDF pages |
| --- | --- | --- | --- |
| [Canadian Income Survey](https://www150.statcan.gc.ca/n1/daily-quotidien/240426/dq240426a-eng.pdf) | 2024-04-26 | 1, 2 | 5, 6 |
| [Farm income](https://www150.statcan.gc.ca/n1/daily-quotidien/240529/dq240529a-eng.pdf) | 2024-05-29 | 1 | 5 |
| [Farm income](https://www150.statcan.gc.ca/n1/daily-quotidien/250528/dq250528a-eng.pdf) | 2025-05-28 | 1 | 5 |
| [Retail trade](https://www150.statcan.gc.ca/n1/daily-quotidien/240920/dq240920a-eng.pdf) | 2024-09-20 | 1, 2, 3 | 4, 5, 6 |
| [Retail trade](https://www150.statcan.gc.ca/n1/daily-quotidien/241122/dq241122a-eng.pdf) | 2024-11-22 | 1, 2, 3 | 4, 5, 6 |
| [Retail trade](https://www150.statcan.gc.ca/n1/daily-quotidien/241220/dq241220a-eng.pdf) | 2024-12-20 | 1, 2, 3 | 4, 5, 6 |
| [Retail trade](https://www150.statcan.gc.ca/n1/daily-quotidien/250123/dq250123a-eng.pdf) | 2025-01-23 | 1, 2, 3 | 4, 5, 6 |
| [Retail trade](https://www150.statcan.gc.ca/n1/daily-quotidien/250822/dq250822a-eng.pdf) | 2025-08-22 | 1, 2, 3 | 4, 5, 6 |

## Answer integrity

The [loader](canada.py) obtains each official release and the corresponding HTML documents t001a-eng.htm, t002a-eng.htm and t003a-eng.htm as applicable from the same dated folder. HTML supplies the labels, periods, units, signs and decimal strings. On the first Income Survey table the HTML format combines year and group in reverse order. Restore the printed parent before the year. Other period labels retain their original order.

Independently compare Poppler print text to the HTML period paths. In grouped household columns, expand each parent across its three visible years. In wrapped headings, continuation fragments must align to distinct heading right edges within two text positions. Compare distinct contiguous unit groups to the printed unit row. Check the ordered sequence of labels and numbers and verify the complete signed numeric vector at the end of each printed row. Require identical MuPDF raster bytes for each single-page slice and its original page. Any failed check invalidates preparation. The [manifest](canada.json) pins the original PDF bytes, normalized HTML records, complete answer set, sliced PDF fingerprints and page raster fingerprints.

The [overlap audit](overlap.json) tested 19 selected pages against 200 DP-Bench files, 1,010 ParseBench files, 15 Federal Reserve documents and ten Treasury documents. It found zero exact byte, sorted token or small grayscale raster matches. This screen can miss altered duplicates.

## Frozen metrics

The primary metric is full_path. A key requires the source page, normalized row label and entire heading including the printed units row wherever present. This includes the shared median constant-dollar unit on the grouped survey table. A source title outside the heading is outside the key. No projection from title or table unit metadata into missing header levels is permitted. A secondary period_path diagnostic drops an exact terminal measurement phrase on either side. It retains parent headings and comparison periods. It measures how many assignments have their row and period relationships in place. It cannot establish correct units.

Fold case, accents, punctuation and spacing. Treat % as percent in headings. Ignore revision and provisional markers following numbers. Ignore a trailing footnote 1 following a letter in the stub. Preserve every fiscal year in headings. Require every normalized publisher row and column path to be unique within its page. Compare finite signed decimals exactly in printed units. The 422 source rows contain 2,114 numerical targets, including 262 negative and 16 zero values, plus four ellipses. Ellipses are missing. An emission at an ellipsis is counted separately.

Require an exact single assignment for credit. Count wrong, multiple, unassigned and exact over the same target universe. Include paired transitions relative to the first arm and family-level totals. A sign-only error is a subset of wrong. Report every emission outside the recognized keys as unverifiable. Diagnostic multiset intersections count matching amounts, label and amount pairs, and heading and amount pairs within each page, allowing coincidental equal values. Require unique source files and first-pass native parse receipts, full character accounting, matching source and layout digests, and in-range word references. Reuse of amount words is reported. Word indices alone cannot verify physical ownership.

## Replay

Use Python 3.12, lxml 6.1.1, blake3 1.0.12, PyMuPDF 1.26.6, Poppler pdftotext 25.03 and curl. Set BENCH to tools/bench. Keep WORK private. The input to the parser is the pdfs directory alone. Generate BASE and TEST with the respective readers from the layouts. Each folder must contain exactly p000.json through p018.json. The output is aggregate JSON.

```sh
umask 077
sha256sum -c tools/bench/forensics_replication/SOURCE.sha256
python -B "$BENCH/forensics_replication/canada.py" "$WORK"
python -B "$BENCH/forensics_replication/overlap.py" "$WORK/pdfs" "$DP" "$PB" "$RESERVE" "$TREASURY"
"$EXE" --library "$LIBRARY" parse "$WORK/pdfs" --plain --words --furniture --jobs 2 \
    --create-output --pdfium "$PDFIUM" -o "$LAYOUTS" --json
python -B "$BENCH/forensics_replication/score.py" "$WORK" \
    --arm base "$LAYOUTS" "$BASE" --arm candidate "$LAYOUTS" "$TEST"
```
