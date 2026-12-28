# Federal Reserve records challenge

Prospective, native PDF, single publisher. The sample is a fixed calendar panel of three release families with repeated templates. This measures downstream financial record recovery on these forms. It gives no estimate for scans, unrelated issuers or general parsing quality.

## Frozen design

Select the first December release of H.4.1, H.8 and G.19 each year from 2021 through 2025. The 15 dates, first physical page, PDF SHA-256 and companion HTML SHA-256 appear in `frb_records.json`. The HTML shell inserts a changing worker identifier in CSS and script tags. On a full HTML digest mismatch, require the pinned ordered raw bytes of every HTML table in the release via `frb_tables.json`. Every PDF requires exact full-file identity. The [Federal Reserve release archive](https://www.federalreserve.gov/releases/) uses `https://www.federalreserve.gov/releases/{series}/{YYYYMMDD}/` and the companion file `{series}.pdf`. Exclude leading notice pages. Keep both printed panels of H.4.1 table 1, H.8 tables 1 and 2 including the liability continuation and both opening schedules of G.19. H.8 table 2 breaks after line 33. Preserve all rows with numeric or missing-value cells, including repeated labels, totals and sparse rows. Five years yield 35 pages, 771 printed rows, 7,768 numeric fields and 365 column paths.

Expand publisher HTML row and column spans to form ordered full header paths. Before scoring, require each complete amount sequence and its preceding label to occur on a distinct line in the printed page via Poppler layout text, allowing preceding lines of a wrapped stub. Require a pixel-exact 72 dpi RGB render after single-page selection in PyMuPDF. The source extraction has no dependency on Librarian. The script locks a canonical SHA-256 covering every generated page digest and normalized reference. Local scratch holds all content.

The full releases comprise 182 pages. Exact file SHA-256, sorted normalized ASCII alphanumeric token bags and grayscale page renders at 96 pixels on the longer edge yielded zero shared digests against 200 DP PDFs and 1,010 ParseBench PDFs (1,012 pages, 94 lacking such tokens). This screen can miss altered duplicates. Reserve downstream confirmation for unrelated data once these results have informed development.

## Primary endpoint

Score by page, across all emitted tables. A key requires a unique publisher row label on that page and the complete normalized column path. Exactly one declared figure under that key must equal the signed decimal amount. Count `exact`, `wrong`, `multiple` and `unassigned` over the same 6,137 keys. `opposite_sign` is a subset of wrong. Missing and multiply assigned keys earn zero. Repeated publisher stubs exclude 1,631 values from this endpoint. An assignment uses the declared label cell, each figure to its right and that figure's declared column path. No column reassignment, best table selection or parser fallback. This is targeted recall. Extra outputs outside the frozen keys have no precision penalty.

Fold case, Unicode compatibility, punctuation and spacing. Remove leading account numbers and trailing footnote numbers in stubs, strip r/p revision markers in period headers, and concatenate hierarchy levels in order. Retain all periods. Compare decimals exactly after sign and separator normalization. Zero is unsigned. Treat ellipses and n.a. as missing.

Diagnostics use pagewise multiset intersection, retaining repeats. `cell_tail` measures contiguous rightmost numeric and missing-value cells against full printed vectors (771). `ordered_values` measures the complete ordered sequence of nonmissing signed figures (761 nonempty rows). `label_vector` also requires the declared stub. `header` measures full column paths. `label_value` and `path_value` are separate partial relationships over all 7,768 numeric fields. Equal repeated values can match by coincidence. Paired gains and losses compare matched multisets within pages.

## Replay

Use Python 3.12 with PyMuPDF 1.26.6, lxml 6.1.1, blake3 1.0.12, Poppler pdftotext 25.03 and curl. Run from the directory containing these scripts. The first command tests scoring logic. The second downloads the pinned public sources to a private work directory and verifies them. The overlap audit accepts local comparator directories. Score each binary in a new workspace with its own library, one worker, and the same PDFium. Bind source and layout digests, require fresh single-attempt native parses and verify the executable digest after scoring. Timings include process startup and local I/O.

```sh
python frb_records_test.py
python frb_records.py "$WORK"
python frb_overlap.py "$WORK/archive" "$DP_PDFS" "$PB_PDFS"
taskset -c "$CPU" python frb_records.py "$WORK" --output "$NEW_DIRECTORY" \
  --pdfium "$PDFIUM" --engine previous "$PREVIOUS" \
  --engine rootplus "$ROOTPLUS" --engine candidate "$CANDIDATE"
```

The aggregate report is `$NEW_DIRECTORY/report.json`. Retain private records and source data locally. Publish aggregate counts, hashes and these replay scripts.
