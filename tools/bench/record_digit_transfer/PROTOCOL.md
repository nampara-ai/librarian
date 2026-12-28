# Native amount transfer trial

Freeze this plan, the generator and its shared scorer before the first parser run.
Generate 30 one-page PDFs outside the checkout. Keep one input directory across
builds and use a fresh parse destination for each. Score every file. Report all
ten groups, including failures. Do not inspect individual parser outputs to
adjust the design.

## Inputs

Each face has one ruled branch budget table with eight rows and three amounts
per row. Each table uses different values and grid boundaries. The signed
revision adds to budget to give the revised amount. The scorer uses the
authored strings including commas, signs, parentheses and decimal places.

| Face | Digit code domain | Exchanged digits | Explicit widths |
| --- | --- | --- | --- |
| Times-Bold | ASCII digits | 2 and 5 | full and control |
| Helvetica-Oblique | high bytes | 3 and 8 | partial |
| Courier-Bold | uppercase letters | 4 and 6 | full and control |

The digit codes for 0 and 9 stay at their WinAnsi positions. Full Differences
lists all ten digits. Partial Differences lists 1 through 8. Each has a clean
ToUnicode map and a map with the stated exchange. The control uses full
Differences with ToUnicode omitted. Each condition appears with and without
a FontDescriptor. Widths include FirstChar and LastChar. Widths vary by face
and coverage, so the design cannot isolate a widths effect.

PyMuPDF renders each file at 144 dpi in grayscale. Require byte equality to
the corresponding plain WinAnsi rendering without custom digit codes.
The key records the raster SHA-256 and the BLAKE3 digest of every source.
Its SHA-256 is pinned in transfer.py. The inputs contain 720 amounts including
216 where the stated exchange changes the literal. Each of the four exchange
groups contains 54 affected and 18 unaffected amounts.

## Measurement

Use the original record_digits scorer. The primary counts are conflicts_exact
and row_column_exact. An exact observation requires matching native text in
the physical amount slot, one table, exact cell text and matching word IDs
for the amount, branch and column heading. Report words, perfect pages and
reread flags separately. A flag earns no accuracy credit. Check the clean
and absent groups for errors and unnecessary rereads. Reject missing, repeated,
retried, reused or degraded parses and source or layout digest mismatches.
These are matched synthetic observations from three page designs. They cannot
estimate error prevalence in other documents.

## Replay

From the repository root use Python with PyMuPDF 1.26.6 and blake3 1.0.12.
Set ROOT to a fresh location outside the repository. Set OUT to a fresh
destination for each executable.

```sh
sha256sum -c tools/bench/record_digit_transfer/SOURCE.sha256
python -B tools/bench/record_digit_transfer/transfer.py "$ROOT"
librarian parse "$ROOT/pdfs" -o "$OUT" --create-output --plain --words --furniture
python -B tools/bench/record_digit_transfer/transfer.py "$ROOT" --layouts "$OUT"
```
