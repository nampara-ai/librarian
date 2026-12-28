# Schedule ownership stress test

This prospective test uses native, one-page synthetic expense reports.
The generator, source labels and checks were prepared independently of the
candidate review rule and parser results. Freeze the rule before examining results.
The study lock covers the generator, scoring dependencies, this protocol and
the reference manifest, which includes each PDF digest.

## Corpus

The 20 layouts each use three renderings. Helvetica has open columns, Times has
horizontal rules and Courier uses a grid. Font and ruling vary together.
The 60 PDFs contain 90 tables, 2,595 printed amounts and 3,750 nonempty cells.
The 865 distinct figure positions repeat across the three renderings.

| Layouts | Purpose |
| --- | --- |
| parallel, twins, past, near | Adjacent schedules with aligned rows, common or disjoint periods, repeated labels and differing gaps |
| staggered, shift, uneven, triptych | Offsets, differing widths, line spacing and three adjacent schedules |
| vertical, composite | Separate schedules on one page, including an uninterrupted wide schedule above two smaller ones |
| wide, aisle, two_years, divisions | One genuine wide table, a broad interior gap or repeated columns under parent headers |
| narrow, one_year, annotated, comparison | Standalone schedules, short columns, marginal and trailing notes |
| memo, letters | Six negative pages with monetary prose in one or two columns |

Each table has one row-label column. Each target links a signed decimal to the
printed source row label and ordered column headers. Captions and notes sit
outside the table. Schedule identity comes from coordinates, including when
the same words and figures recur on a page. Each column ends in a signed sum.

## Scoring plan

Use the shared record scorer unchanged with a three-render pairing count.
Check each PDF's native words against per-cell token counts and the remaining
page text. Verify the source sums, ideal records and a deliberate exchange
of identical labels between tables. The exchange must produce four ownership
errors. Abort if any source, receipt, word accounting or integrity check fails.

Report exact, wrong-owner, wrong-value, incomplete and omitted targets, plus
untraced figures, false tables on negative pages and merges or splits.
For the review audit count wrong-owner figures and affected tables remaining
outside review. Any escaped wrong owner is a counterexample to complete
protection. Quantify review workload in tables and exact figures routed,
including the separate and standalone controls. Report value errors,
incomplete attribution and untraced figures separately. The table audit covers
emitted records. Use the whole-page report to assess omissions. Compare
unchanged inputs across arms, if supplied. Keep all layouts and renderings.
Results describe a constructed set with repeated rows and correlated styles.
They cannot establish a population error rate or a guarantee of safe release.

## Reproduction

Use Python 3.12, ReportLab 4.4.10, PyMuPDF 1.26.6 and the blake3 package.
Run from the repository root. Set WORK to a fresh path outside the checkout.
Supply paths to the Librarian binary and PDFium shared library.

```sh
python tools/bench/record_schedules/schedules.py --work "$WORK" \
    --pdfium "$PDFIUM" --arm "test=$BINARY"
python tools/bench/record_challenge/review_audit.py "$WORK" "$WORK/corpus"
```

Use `--work` alone for generation and preflight. Repeat `--arm NAME=PATH`
for paired comparisons. The work directory contains the corpus and, when
scoring, executable pins, per-arm layouts, records, evidence and report.json.
Keep these artifacts private and outside version control.
