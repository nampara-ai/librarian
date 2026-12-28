# Treasury statement transfer panel

This is a source-separated test of signed amount ownership in monthly financial statements. The challenge uses a new publisher for the records experiment. One issuer contributes three recurring layouts across ten dates. Repeated periods and repeated amounts are correlated across pages and statements. The primary count is targeted recall of declared links on these schedules. The design measures a single-page workflow. It gives no evidence about the frequency of defects in other issuers, scans, or independent customer statements.

## Publisher and selection

* Source [U.S. Treasury Monthly Treasury Statements](https://fiscaldata.treasury.gov/datasets/monthly-treasury-statement/). The [Fiscal Data API terms](https://fiscaldata.treasury.gov/api-documentation/) permit commercial use, modification and redistribution of the data. Raw PDFs, API rows, text and parser outputs stay outside the repository.
* Calendar panel of every June and September statement in fiscal years 2021 through 2025. Use Table 3, Table 4 and Table 9 at physical pages 9, 10 and 38. These cover a four-column summary with budget estimates, a nine-column receipts schedule with three parent period headings and a three-column summary by function. Dates and table numbers determine all requests. The parser gets 30 individual pages with opaque stems. The answer path gets the corresponding dated API tables.
* [Source loader](treasury.py) retrieves the PDFs and API rows. [Manifest](treasury.json) pins the original PDF bytes and the sorted publisher label and amount fields. Every slice must render identically to its source page in MuPDF. The frozen answer digest includes the slice BLAKE3 and rendered page SHA-256, typed signed values, column headings, date and physical page. A changed digest invalidates replay.
* [Overlap audit](overlap.json) compared 30 selected pages to 200 DP-Bench files, 1,010 ParseBench files and 15 prior Federal Reserve releases. All three comparisons had zero exact slice-byte, normalized token or 96-pixel grayscale image hash matches. The complete 400-page Treasury archive includes one small raster hash shared with ParseBench outside the selected pages. The screen can miss altered duplicates.

## Independent answer construction

Use the publisher's classification description, record date, print order and source amount fields. Use the complete visible column paths transcribed from the published headers. Table 4 repeats three leaves under three periods. Header matching uses all levels in printed order. The title and classification column stay outside the path.

Treasury reports these pages in millions. Divide API dollar amounts by 1,000,000 before rounding to whole millions using decimal half-up rounding. The current-year budget estimate in Table 3 is already in millions. Omit null and rounded-zero fields, including the small-value marker and absence of transactions. These cells are outside the signed target universe. The table may still expose an amount there, which the scorer counts separately. No rounding tolerance applies to a candidate.

For 27 pages the loader checks the source label followed by each ordered nonzero amount sequence from the API against Poppler layout text. It tolerates a single footnote marker 1 before or after the first figure. This check covers 1,150 rows and 4,588 unique keys. It verifies the ordered printed values, with logical positions determined by API fields. The September 2023 release has unusable Poppler text on the selected pages. The preparer checked the three rendered pages visually for table identity, headers and representative values. Those 128 rows and 514 keys retain API answers without full text reconciliation. Preserve the legacy_encoding group, poppler group and combined totals in every result. No parser output informed source selection or reconciliation.

## Scoring

All 30 pages contribute 6,156 printed nonzero numbers. Exclude 1,054 targets whose normalized row labels repeat among the page's numerical rows. The remaining 5,102 eligible keys include 240 negative targets. Score every declared figure across all emitted tables on the page. A key comprises the source page, unique row label and complete header path. Fold Unicode compatibility and case, remove punctuation and spacing, and ignore a terminal footnote 1 after a letter in a row label or after Year in a heading. Preserve all other digits and signs in amount comparisons.

Require one assignment at the key with the exact signed decimal value in printed units. Unassigned, multiple, wrong and exact partition the denominator. A multiple assignment receives zero credit even when one copy is correct. Report sign-only errors as a subset of wrong. An exact link with the word million or millions in the declared unit field receives a separate diagnostic count. This count checks the unit marker, with no verification of currency or title.

Record all emitted figures. Report assignments at omitted publisher cells and emissions outside verifiable keys separately. These latter emissions include ambiguous labels and incomplete paths. They have unknown correctness. The signed amount, stub plus amount, and path plus amount diagnostics are page-local multiset intersections over all 6,156 values. They can match coincidental repeats. Word-address counters flag missing and reused references. An in-range word address does not certify physical ownership. Require one matching source/layout digest and successful first-pass native accounting per page. Keep every group and all paired key transitions. An input can be a genuine parser miss even if arithmetic checks pass.

## Private replay

Use Python 3.12, blake3 1.0.12, PyMuPDF 1.26.6, Poppler pdftotext 25.03, curl, and fresh private output directories. Set BENCH to tools/bench and go to the repository root. The initial parse uses a single binary. Generate separate BASE and TEST folders of p000.json through p029.json using the respective records readers on that same layout directory. Each record file must carry source_blake3 and its list of tables. Pass distinct layout folders when comparing different parser builds. The first arm supplies the reference for paired counts. Include all source documents.

```sh
umask 077
sha256sum -c tools/bench/forensics_transfer/SOURCE.sha256
python -B "$BENCH/forensics_transfer/treasury.py" "$WORK"
python -B "$BENCH/forensics_transfer/overlap.py" "$WORK/archive" "$DP" "$PB" "$RESERVE"
"$EXE" --library "$LIBRARY" parse "$WORK/pdfs" --plain --words --furniture --jobs 2 \
    --create-output --pdfium "$PDFIUM" -o "$LAYOUTS" --json
python -B "$BENCH/forensics_transfer/score.py" "$WORK" \
    --arm base "$LAYOUTS" "$BASE" --arm candidate "$LAYOUTS" "$TEST"
```
