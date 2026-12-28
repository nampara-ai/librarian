# Period headings across neighboring schedules

This targeted stress control addresses a previously identified risk of assigning a
figure to the wrong period or neighboring schedule. The generator author used no
parser results or review rules. Freeze the inputs and scoring dependencies before
running any parser. Keep every case and arm, with no tuning on this set.

## Design

Each design uses three compressed one-page PDFs with separate text calls per
cell. Helvetica uses open space. Times and Courier use light rules under groups
and above the body and total. All figures are in USD, with distinct signed
amounts per page, credits in parentheses or with a minus, and arithmetic totals.
Figures repeat across matched designs to isolate placement effects.

- Eight parallel designs show independent state and city park schedules. Each
  repeats the same two regional headings, Q1 and Q2 leaves and six row labels.
  Cross extra space inside a pair (0 or 16 points), between regions (4 or 38)
  and between schedules (14 or 84). Each numeric cell is 58 points wide.
- Four single statements use one stub and four regions with the same eight
  columns of amounts. Cross the first two spacing factors above.
- Two mixed designs pair region over quarter with quarter over actual and
  budget. Align their tops or move the right schedule down one row.
- Controls include twin flat schedules, one six-month statement and one- and
  two-column notices with financial text. The notices contain no tables.

Paints and matched layouts are repeated measures. Report descriptive counts,
including outcomes by design, without estimating real-world error rates.

## Replay

Use Python 3.12, ReportLab 4.4.10, PyMuPDF 1.26.6 and blake3 1.0.12.
Run from the repository root with a fresh work directory outside the checkout.

```sh
python -B tools/bench/record_periods/periods.py --work "$WORK" \
  --pdfium "$PDFIUM" --arm "base=$BASE" --arm "candidate=$CANDIDATE"
python -B tools/bench/record_challenge/review_audit.py "$WORK" "$WORK/corpus"
```

Omit both executable options for source validation alone. The lock pins the
protocol, generator, shared scripts and reference manifest including PDF digests.
Preflight checks geometry, every extracted word against its source cell or
notes, totals, paths and ideal records. Swapping identical regional headings
between schedules must misattribute 24 figures. The ideal counts are a scorer
check. Keep them separate from observations.

Use the shared record challenge scorer for exact row, ordered header ancestry
and signed value by source word. Report wrong owners, wrong values, incomplete
and omitted figures, splits, merges, untraced figures and false tables on
notices. Use the separate review audit to check errors in emitted tables with
a warning, a warning confined to another table, or no warning on that page.
Include missing figures in the main report. Retain arm hashes and receipts.
