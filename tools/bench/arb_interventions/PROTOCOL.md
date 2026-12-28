# Intervention study for monetary signs

Lock the candidate policies, documents and measurement code before opening
predictions. This panel tests a family of visual interventions. Report all
variants and label any subsequent tuning on these pages as development.

## Construction

The schedule author produced three new fictitious reports independently of
candidate outputs. Each contains ten rows and either three, four or five
amount columns. One uses descending fiscal periods, another has a repeated
leaf pair in two divisions and a third uses receivable age buckets. Column
widths differ within each schedule. The body uses bold monospaced, oblique
sans serif and italic serif type. Row heights vary within and across pages.
One ruling draws complete cells. The other uses horizontal table limits
and a shared heading separator. A divided parent header also has a
separate underline for each group.

Each schedule and ruling has six variants.

* unsigned prints positive magnitudes.
* inline uses joined leading signs.
* raised places separated signs to either side, above the numeral baseline.
* lowered moves the same marks below the baseline.
* distant spreads signs out toward the field sides with mixed elevation.
  The first and last currency rows reserve space for their dollar symbols.
* parentheses surrounds credits with two separate glyphs displaced in
  opposite vertical directions. The remaining entries omit explicit signs.

Elevations are 0.43, 0.61 and 0.84 times the body font size. Numeric
magnitudes, digit right edges, baselines, stubs, paths and vacant positions
are fixed within each schedule and ruling. The six renderings of each
position are correlated. The open forms are particularly ambiguous. Their
reference records the intended column. A decision to withhold a doubtful
claim remains visible in the abstention counts.

The 36 documents have 1,224 amounts, 340 negatives, 280 explicit plus
signs and 288 separate currency symbols. There are 144 standalone dashes
and 72 empty positions. The panel measures sensitivity to these authored
interventions. It provides no estimate of prevalence in real statements.

## Controls

The SHA-256 of key.json is
`5eff4bbd522a8b4ce545ffa6646b81832978773ee6d3e109373880544b64c0ab`.
Each source PDF is bound by BLAKE3. Repeated generation gave identical
PDF bytes and keys. PyMuPDF checks printed words inside the authored
rectangles. Poppler independently recovers the digits, signs, captions,
vacancies and coordinates. Its ideal records scored 1,224 strict matches.
Mutation tests exercise omitted amounts, sign reversal, discarded sign
evidence, an imported dash, reversed headings and a second partial claim
against a numeric core.

Apply the [shared ownership rules](../forensics_sign_check/PROTOCOL.md).
A strict match requires all original amount words, exact signed value,
normalized row and every ordered heading level. A second claim on a
digit core invalidates that match. Label scoring uses normalized strings.
Report strict_exact divided by targets and by emitted. Also preserve
wrong_polarity, wrong_owner, unlocated_numeric_claims, placeholder_claims,
with_placeholder_word, negative_strict_exact, explicit_plus_strict_exact
and currency_strict_exact. Abstentions are targets with no claim located
by the full digit core. Unmatched emissions counts emissions failing the
strict test. These diagnostics can overlap.

The matched section compares each case against the identical position
under inline rendering. It counts gained, lost, retained and neither.
For unsigned the expected sign changes on credit positions. The all_six
group separately counts the 204 underlying positions by success on
all six variants and on none of them. Same-position evidence across
ruling styles can be correlated as well.

## Replay

Use Python 3.12, ReportLab 4.4.10, PyMuPDF 1.26.6, blake3 1.0.12,
lxml 6.1.1 and Poppler pdftotext 25.03.0. Keep all generated keys, PDFs,
native layouts and projection directories private. From the repository
root, create new output locations and run the following commands.

```sh
umask 077
D=tools/bench/arb_interventions
sha256sum -c "$D/SOURCE.sha256"
python -B "$D/make.py" "$WORK"
python -B "$D/verify.py" "$WORK"
"$EXE" --library "$LIBRARY" parse "$WORK/pdfs" --plain --words --furniture \
  --jobs 2 --pdfium "$PDFIUM" --create-output -o "$LAYOUTS" --json > "$WORK/parse.log"
```

Run every reader on the same layouts, with each REPORTS directory
containing one projection JSON per input stem including the layout hash.

```sh
python -B "$D/score.py" "$WORK" "$LAYOUTS" "$REPORTS"
```
