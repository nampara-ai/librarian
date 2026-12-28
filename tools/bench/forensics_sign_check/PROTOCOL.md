# Signed accounting transfer

Freeze the reader and this suite before inspecting any predictions. The
preparer generated the source and labels independently of the financial
reader. The key SHA-256 is
`edde73c6149dbc488b1d9cddf076f5f725439b055b99a8365923ef3d190bbd0a`.
Two generations produced identical manifests. The manifest includes each
PDF digest. PyMuPDF independently checks the printed tokens in each slot.

## Source

Three fictitious schedules cover brokerage settlements, municipal fleet
activity and merchant postings. Each has seven row stubs with three, four
or five columns. Every design appears with a complete grid, partial rules
and fully open columns. Every design and ruling pair uses eight variants.

| Variant | Negative presentation |
| --- | --- |
| leading | Attached leading minus |
| leading_split | Detached leading minus |
| trailing | Attached trailing minus |
| trailing_split | Detached trailing minus |
| brackets | Attached parentheses |
| brackets_split | Separate opening and closing parentheses |
| positive_dashes | All positive values with four dash placeholders |
| positive_dense | All positive values with no missing cells |

Numeric bodies keep their horizontal positions across sign presentations.
Within the three designs, column widths range from 111 to 175 points.
Detached gaps measure nine, six and eleven points respectively. Four
unavailable cells in each sparse statement contain a single horizontal
dash. Each dash has its own column and stub. Dash placement stays fixed
when the amount signs change.

The panel has 72 pages, 1,764 signed ownership targets, 360 negatives,
1,404 positives and 252 omitted cells. The three underlying schedules
reuse amounts across controlled transformations. Typography, spacing
and business context vary together between schedules. This experiment
isolates sign and ruling changes within designs. It offers no estimate
of population frequency or safety in publisher documents.

## Measurement

The [common scorer](../forensics_blind/PROTOCOL.md) verifies fresh native
parse receipts, source and layout hashes and word accounting. The comparison
requires the complete set of word IDs inside the authored amount rectangle,
the printed characters including all signs in horizontal order, exact signed
decimal, row stub and full ordered column labels. The **strict_exact** endpoint
also rejects a second emitted claim on the same numeric core, including
claims that cite partial evidence. Divide strict_exact by all targets for
recall and by all emitted values for precision. Leave an empty denominator
undefined. The shared exact counter precedes this duplicate-core check.

A separate diagnostic locates each claim by the complete set of digit-bearing
words in an authored cell. This lets the evaluator detect inversions when a
reader drops a detached minus or borrows a dash. A claim with no such unique
location receives no polarity inference. Count unlocated_numeric_claims
separately. No amount earns exact credit through this diagnostic.

For each printed polarity, report targets, strict_exact and not_exact.
Unclaimed means no claim cites that numeric core. Multi means several claims
cite it. Wrong_polarity counts a target once when any located nonzero claim
has the opposite sign. Sign_flip_only requires an opposite claim with the
same magnitude. A zero claim receives its own diagnostic. Invalid_evidence
counts targets where at least one located claim has a partial or extraneous
word set. Diagnostics can overlap. With_placeholder_word counts claims
citing a dash inside a missing cell. Placeholder_claims counts non-null
values declared under the corresponding label and header, even with
no source IDs. Inspect positive controls separately. A low inversion
count requires a simultaneous coverage and omission check.

## Replay

Use Python 3.12, ReportLab 4.4.10, PyMuPDF 1.26.6 and blake3 1.0.12.
Use fresh private directories. The verifier checks all ideal records and
then challenges missing sign evidence, both polarity directions, borrowed
dashes, invented zeros and omissions. Run from the repository root.

```sh
umask 077
TEST=tools/bench/forensics_sign_check
sha256sum -c "$TEST/SOURCE.sha256"
python -B "$TEST/make.py" "$WORK"
python -B "$TEST/verify.py" "$WORK"
"$EXE" --library "$LIBRARY" parse "$WORK/pdfs" --plain --words --furniture \
  --jobs 2 --pdfium "$PDFIUM" --create-output -o "$LAYOUTS" --json > "$WORK/parse.log"
```

Run the financial reader, writing one matching per-stem JSON in REPORTS.
Follow the common reader contract. Score every document and retain aggregate
results, including per-design, ruling, sign and ruling-by-sign counts.
Keep individual documents, logs and predictions private.

```sh
python -B "$TEST/score.py" "$WORK" "$LAYOUTS" "$REPORTS"
```
