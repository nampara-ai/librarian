# Unequal group sizes with sparse postings

This supplemental falsification test checks signed value attribution when a
page includes a single-child parent beside two wider groups. Freeze the
reader arms before opening the first results. Use all pages. Retain failed
arms and classify any subsequent use for tuning as development.

## Design

Three fictitious native schedules contain six numeric columns in three
groups. Their parent spans in reading order are 1, 2, 3 for harbor
maintenance, 3, 1, 2 for municipal benefits, and 2, 3, 1 for crop inventory.
Every design reuses at least one child title under different parent labels.
Column widths, typeface, body size, and stub labels differ between schedules.
The documents include a fiscal year in the caption, an explanatory line
and a page number outside the table.

Each schedule appears without rules, with separate group underlines and
two horizontal rules, and with a boxed grid and merged parent headers.
The four sign conditions are all positive, attached parentheses, detached
minus marks on either side, and detached parentheses. Digit placement
varies within a column. Cases share underlying magnitudes and missing
positions. The missing pattern rotates between designs. Each document
contains two complete rows and six sparse rows, including one with two
amounts. A standalone dash denotes a missing posting. A minus attached
to a monetary amount can denote a credit even if the printer separated it
into a distinct word.

There are 36 one-page PDFs, 1,260 monetary observations including 297
negatives, 252 standalone dashes and 216 blanks. The loose condition
contains 45 prefixes and 54 suffixes. Three schedule designs and their
controlled transformations cannot estimate the frequency of defects in
real filings.

## Verification and scoring

Two generations produced identical PDFs and keys. The key SHA-256 is
`b2ebe530c7da6f15a7e1a1d6aac3cc88f36ab8212abafe2b69d6e074156343a7`.
The key binds each document by its BLAKE3 hash. PyMuPDF checks every word
against the authored rectangles. A separate Poppler pass locates every
monetary string, recovers its sign and magnitude, checks empty slots and
then exercises the scorer with ideal values. Negative controls exchange
parents above the same leaf, omit detached punctuation, invert a sign or
borrow a stand-alone dash.

Use the [unchanged sign scoring rules](../forensics_sign_check/PROTOCOL.md).
Report strict_exact over all targets and over emitted figures, alongside
negative_strict_exact, wrong_owner, wrong_polarity, negative_unclaimed,
positive_unclaimed, unlocated_numeric_claims, placeholder_claims and
with_placeholder_word. Display each design, rule and sign condition.
Keep the first scores separate from results on publisher schedules.

## Replay

The study used Python 3.12.16, ReportLab 4.4.10, PyMuPDF 1.26.6, blake3
1.0.12, lxml 6.1.1 and Poppler pdftotext 25.03.0. Use fresh private
directories. Run from the repository root. Retain aggregate results only
in version control. Keep the key, inputs, layouts and projections private.

```sh
umask 077
D=tools/bench/forensic_counter
sha256sum -c "$D/SOURCE.sha256"
python -B "$D/make.py" "$WORK"
python -B "$D/verify.py" "$WORK"
"$EXE" --library "$LIBRARY" parse "$WORK/pdfs" --plain --words --furniture \
  --jobs 2 --pdfium "$PDFIUM" --create-output -o "$LAYOUTS" --json > "$WORK/parse.log"
```

Run each reader on the same layouts. Write each projection to a separate
REPORTS directory using one JSON file per document stem. Score with

```sh
python -B "$D/score.py" "$WORK" "$LAYOUTS" "$REPORTS"
```
