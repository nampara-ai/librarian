# Credit ownership across horizontal borders

Freeze inputs, scorer and candidate code before reading any predictions.
Include all variants. Any subsequent changes make these development pages.

## Matched interventions

Two tall one-page financial schedules use different page widths and heights,
typefaces, amount widths, column counts and label styles. Each has twelve
body rows in six pairs. Row heights vary and one amount per pair of rows in
the first column deliberately repeats its magnitude. Three positions per
page are unavailable. A printed legend specifies how to interpret an isolated
minus in an occupied field and a bare dash in a vacant field.

Both ruling styles draw every row boundary. One has the full vertical grid.
The other has stub and outside dividers. Within each pair of documents,
move the six horizontal boundaries separating upper and lower rows across
fixed credit marks. Print all signs 15 points inside the field on the left,
10 points inside on the right, or 4 points inside on the left. Those cases
are leading, trailing and remote. Every glyph remains stationary, including
the marks. The text commands and positions match across members of each
pair. The altered boundary assigns each mark to a different row. The
inline control moves the signs with the designated row onto its baseline,
using the same left offset as the leading condition.

The 32 PDFs have 1,248 amounts including 424 negatives and 96 unavailable
slots, consisting of 72 blanks and 24 bare dashes. Six hundred twenty-four
matched positions comprise 318 sign switches with stationary text, 150
stable controls with stationary text, 106 sign switches with inline text
and 50 stable controls with inline text. The two designs and closely
related interventions provide limited population evidence. Preserve this
falsification result separately from real financial statements.

## Reference controls

The key SHA-256 is
`674949fc28534576ccfc0a4116f6ceac5066efc88d88b1ea7807822806e2fb58`.
Each source hash uses BLAKE3. A second build reproduced the same inputs.
PyMuPDF validates placement, reads physical horizontal cuts and recovers
the text operators. Poppler verifies actual captions and signed amount
text independently. The ideal projection scored every amount and both
sides of every matched position correctly. Mutation checks exercise a
missing sign, invented positive, abstention and cross-row label swap.

Use the [existing ownership measures](../forensics_sign_check/PROTOCOL.md).
Report strict_exact over all targets and all emissions, negative_strict_exact,
abstentions, wrong_polarity, wrong_owner, unmatched_emissions, placeholder_claims
and unlocated_numeric_claims. Abstentions count targets lacking a claim
on their complete digit core. Unmatched emissions include every claim failing
the strict endpoint. Inspect twins.static_flip.both_exact over 318 and the
corresponding inline_flip count over 106. The upper_only and lower_only
results expose directional preferences. A method scoring zero wrong signs
can also abstain on all exposures.

## Reproduction

Use Python 3.12, ReportLab 4.4.10, PyMuPDF 1.26.6, blake3 1.0.12,
lxml 6.1.1 and Poppler pdftotext 25.03.0. Use fresh private directories
and keep generated files, keys, layouts and projections outside the
checkout. Run from the repository root.

```sh
umask 077
D=tools/bench/arb_lastmarks
sha256sum -c "$D/SOURCE.sha256"
python -B "$D/make.py" "$WORK"
python -B "$D/verify.py" "$WORK"
"$EXE" --library "$LIBRARY" parse "$WORK/pdfs" --plain --words --furniture \
  --jobs 2 --pdfium "$PDFIUM" --create-output -o "$LAYOUTS" --json > "$WORK/parse.log"
```

Score every projection arm separately against the same layouts and native
receipts. Supply one JSON file per source stem.

```sh
python -B "$D/score.py" "$WORK" "$LAYOUTS" "$REPORTS"
```
