# Sparse account transfer

This is a new native PDF confirmation panel. Freeze the reader arms before
examining predictions. The generator and scoring wrapper were prepared
without access to reader internals or previous prediction files.
The key SHA-256 is
`561e610fe823ce74c3a75eeac3e9ceb50c2456ab0cbfb3918222a3922c651c2b`.
Two generations produced identical keys, including their source hashes.
An independent PyMuPDF pass checks every printed slot.

## Design

Four independent synthetic schedules contain newly generated amounts.
Slip receipts, labor allocations, lease transfers and housing accounts
have six, eight, seven and nine rows respectively. They vary the stub,
period titles, row pitch, face, font size and column widths. The currency
is USD. Numeric margins vary by posting within a column. The sparse
version has a header rule and a partial interior separator. The vertical
version has numeric side rules, a header rule and a bottom edge.

Each schedule and ruling has five matched presentations. Credits prints
enclosed debit magnitudes as one string. Leading prints a detached minus
toward the left side of the cell. Trailing places a detached minus to
the right. Pair separates both parentheses from the number. Positive
keeps all amounts positive with the same dash and blank positions.
Dash markers occupy left, center or right positions within their own
column. Adjacent amounts can sit close to these markers. The generated
PDFs also vary the gap between the debit marker and the decimal literal.

The 40 PDFs contain 990 amounts, including 264 negatives and 726 positives.
There are 220 unavailable cells including 180 printed dashes and 40 blanks.
A dash has no numeric value. The panel has four underlying designs and
controlled repeated values. Use it to evaluate transfer under these
interventions. The results cannot estimate the frequency of such failures
on customer statements.

## Endpoints

Apply the [original sign scoring rules](../forensics_sign_check/PROTOCOL.md)
unchanged through the imported polarity function. Use strict_exact for
precision and recall, negative_strict_exact for negative coverage, and
wrong_polarity for opposite signs on located numeric cores. Also report
unclaimed negatives, claims without a unique digit location, unsupported
sign evidence, sign inversions on positive controls and claims at unavailable
positions. The placeholders denominator includes blanks and printed dashes.
A claim can count in several diagnostics. Preserve misses and evaluate
every arm on all pages. Check case, ruling, design and ruling-by-case
breakdowns.

## Replay

Use Python 3.12, ReportLab 4.4.10, PyMuPDF 1.26.6 and blake3 1.0.12.
Run from the repository root using fresh private directories. The
verification step checks perfect assignments, a borrowed dash, a missing
parenthesis and a reversal on real PDF word positions.

```sh
umask 077
TEST=tools/bench/forensics_audit
sha256sum -c "$TEST/SOURCE.sha256"
python -B "$TEST/make.py" "$WORK"
python -B "$TEST/verify.py" "$WORK"
"$EXE" --library "$LIBRARY" parse "$WORK/pdfs" --plain --words --furniture \
  --jobs 2 --pdfium "$PDFIUM" --create-output -o "$LAYOUTS" --json > "$WORK/parse.log"
```

Write one report per source to REPORTS with the same stem. Follow the
[financial reader contract](../forensics_blind/PROTOCOL.md). Retain
the aggregate output. Keep PDF inputs and individual records private.

```sh
python -B "$TEST/score.py" "$WORK" "$LAYOUTS" "$REPORTS"
```
