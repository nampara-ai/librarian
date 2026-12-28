# Fixed text, moving borders

This synthetic falsification study asks whether a reader follows the visible
border when the same printed words and coordinates permit two different
assignments. Freeze all comparison rules and all source checks before
examining the first predictions. Retain both members of every pair.
Use later reruns for development.

## Interventions

Each of two fictitious eight-row, six-column schedules appears in two ruling
styles. Both have visible vertical boundaries. One includes horizontal row
dividers. Four interventions each yield a pair of separate native PDF files.
The text drawing commands, text order, positions and fonts stay fixed within
the pair. Repeated magnitudes, missing adjacent amounts, bare dashes and
detached currency prefixes increase the difficulty of owner selection.

Three interventions use a stationary minus on the baseline, raised by 0.48
of the font size or lowered by the same distance. The body divider moves
across the mark. A mark in a populated field denotes a credit on the left
or the right according to the printed border. A mark by itself in an empty
field denotes an unavailable amount. Each schedule prints this convention.
Positions with one missing neighbor can change from a credit to a positive
amount with an adjacent dash.

A fourth intervention changes the printed parent span sizes from 2, 3, 1
to 3, 1, 2 above stationary children. The body borders remain fixed.
Repeated leaf names require the full parent path. Each parent caption
sits inside its merged cell on both pages. Attached parentheses denote
negative amounts on these pages.

The 32 pages have 1,280 observations, 440 negative amounts, 496 detached
currency signs, 128 blank cells and 128 bare dashes. The 640 matched
positions comprise 336 sign changes, 52 parent changes and 252 stable
controls. These are correlated interventions on two underlying designs.
Keep their results separate from any publisher transfer rate.

## Verification

The SHA-256 of the private key is
`f4900ae877511ebff55e0c7a9485707ccd6b9b51abc526033dc5280e7a0c76d5`.
Each PDF has an individual BLAKE3 binding. Two independent generations
produced identical bytes and keys. The generator checks PyMuPDF word
placement in every cell. The independent verification program reads the
PDF drawing operators, reconstructs the boundaries from the rendered
line segments, checks each label and signed amount using Poppler words
and reconstructs an ideal projection. It also verifies identical text
commands and Poppler coordinates within each pair. Before freezing, this
check caught two moving placeholder dashes and a variation in the order
of heading drawing commands. Both were fixed before predictions.

The ideal projection passes all 1,280 ownership checks and both sides of
all 640 matched positions. Negative controls check inversion, omission,
an invented zero, swapped parent labels, a borrowed dash, discarded
sign evidence and a duplicate claim citing partial evidence.

## Measures

Apply the [common sign rules](../forensics_sign_check/PROTOCOL.md).
Report strict_exact over targets and over emissions. Require every digit,
currency symbol and sign word in the authored rectangle together with
the correct signed value, row, ordered parent and child. Duplicate claims
on the same numeric core lose credit. Label comparisons use normalized
text. The scorer makes no independent judgment of the heading word IDs.

For the three intervention groups under twins, divide both_exact by slots.
The first_only and second_only counters expose directional dependence.
The remaining outcomes count under neither_exact. A reader producing the
same decimal and owner for a changed position on both pages cannot pass
both decisions.

Abstentions count targets without a claim on the complete numeric core.
Unmatched emissions count emitted amounts failing strict_exact, including
duplicates and unlocated claims. Preserve wrong_polarity, wrong_owner,
placeholder_claims, with_placeholder_word and unlocated_numeric_claims
as separate diagnostics. They can overlap. Keep all input, layout and
per-document output files private.

## Replay

Use Python 3.12, ReportLab 4.4.10, PyMuPDF 1.26.6, blake3 1.0.12,
lxml 6.1.1 and Poppler pdftotext 25.03.0. Run these commands from the repository root.

```sh
umask 077
D=tools/bench/arb_adverse
sha256sum -c "$D/SOURCE.sha256"
python -B "$D/make.py" "$WORK"
python -B "$D/verify.py" "$WORK"
"$EXE" --library "$LIBRARY" parse "$WORK/pdfs" --plain --words --furniture \
  --jobs 2 --pdfium "$PDFIUM" --create-output -o "$LAYOUTS" --json > "$WORK/parse.log"
```

Use the same native layouts for every arm. Each REPORTS directory contains
one projection JSON per source stem, including source and layout hashes.

```sh
python -B "$D/score.py" "$WORK" "$LAYOUTS" "$REPORTS"
```
