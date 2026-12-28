# Partial digit names in Type 1 fare tables

Freeze the generator, shared scorer, protocol and input key before parsing.
Use every document and a fresh output directory per build. Report each group,
including failures. Keep individual parser outputs out of design decisions.

## Inputs and controls

Each of six designs has five matched one-page PDFs. A ruled table has seven
routes and four money columns. Fares plus signed fees and refunds equal net
receipts. Each row uses one parenthesized amount and one leading minus. The
generator writes the expected strings and physical cell boundaries directly
from integer cents and page coordinates. Each design uses all ten digits.

The amount font uses a standard Latin Type 1 face with WinAnsiEncoding as
the base. The explicit digits below correspond in order to the decimal
source bytes. Every other printed digit uses its inherited ASCII slot.
The high-byte designs leave the corresponding original ASCII digits unused.
Each exchange changes the two ToUnicode destinations for the stated printed
digits. All punctuation and other used digits retain coherent destinations.

| Face | Explicit digits | Source bytes | Explicit swap | Inherited swap | Cross swap |
| --- | --- | --- | --- | --- | --- |
| Times-Italic | 29 | 50, 57 | 2/9 | 3/8 | 9/8 |
| Helvetica-Bold | 047 | 215, 208, 212 | 0/4 | 1/9 | 7/9 |
| Courier-Oblique | 5813 | 56, 49, 51, 53 | 5/8 | 2/7 | 3/7 |
| Times-BoldItalic | 63092 | 202, 206, 203, 200, 201 | 6/3 | 5/4 | 2/4 |
| Helvetica-BoldOblique | 740158 | 48, 55, 52, 56, 49, 53 | 7/4 | 9/6 | 8/6 |
| Courier-BoldOblique | 9482 | 57, 52, 56, 50 | 9/4 | 0/6 | 2/6 |

Each group contains 168 amounts. The absent control omits ToUnicode. The
coherent control maps every used character to the printed glyph. Both retain
the partial Differences dictionary. The explicit swap affects 123 literals
with named evidence on both exchanged slots. The inherited swap affects 124
literals with no explicit evidence on either exchanged slot. The cross swap
affects 116 literals with one explicitly named slot. Report these last two
groups separately to track the ambiguity of a repair based on named slots.
Use the visible string as the answer in every group.

Render each source and a separately written plain WinAnsi reference page
with PyMuPDF at 144 dpi in grayscale. Require identical pixels. The locked
key includes each reference raster SHA-256 and each source BLAKE3 digest.

## Measurement

Use record_digits/trial.py to score all 840 amounts. Report conflicts_exact
and row_column_exact as primary counts. An exact amount requires native text
in the authored physical slot and a single table with exact text, spans and
matching word IDs at the amount, route and heading anchors. Preserve every
sign, decimal place and separator. Report native word accuracy, perfect
pages and reread counts separately. A reread flag earns no accuracy credit.
Reject missing, duplicated, degraded, reused or retried parses and mismatched
digests. The six sets of repeated values support a matched comparison.
They cannot estimate prevalence in customer documents.

## Replay

Use PyMuPDF 1.26.6 and blake3 1.0.12. From the repository root, set ROOT
to a fresh directory outside the checkout. Generate once. Set OUT to a
fresh destination for each executable.

```sh
sha256sum -c tools/bench/record_digit_partial/SOURCE.sha256
python -B tools/bench/record_digit_partial/partial.py "$ROOT"
librarian parse "$ROOT/pdfs" -o "$OUT" --create-output --plain --words --furniture
python -B tools/bench/record_digit_partial/partial.py "$ROOT" --layouts "$OUT"
```
