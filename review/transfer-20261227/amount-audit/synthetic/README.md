# Matched financial sign and separator challenge

Five separately drawn financial layouts each carry twenty authored cells. Every page has one control and six altered metadata variants. The 700 placements repeat 100 source cells. A printed dash, an unsigned zero, and a parenthesized zero recur on each design. The preparer used no candidate readings or detector code. Each design uses a fresh deterministic sample of values. The PDF writer was reused for the page container and embedded faces.

## Design

| Key | Document | Embedded TrueType faces | Encoding | Sizes in points | Printed convention |
| --- | --- | --- | --- | --- | --- |
| dock | Two-period settlement | IBM Plex Sans regular and bold | Type 0 explicit CID-to-GID | 11.25 | 1,234.56 |
| market | Compact four-column balance | Barlow Condensed regular and bold | Simple WinAnsi | 7.25 to 8.25 | 1.234,56 |
| reserve | Long reserve list | Bodoni Moda regular and bold italic | Type 0 Identity CID-to-GID with anonymous glyph programs | 13 and 15 | 1,234.56 |
| meter | Paired meter slips | DM Mono regular and italic | Type 0 explicit CID-to-GID | 12.5 | 1.234,56 |
| grant | Four separate regional groups | Nunito italic and bold | Type 0 Identity CID-to-GID with anonymous glyph programs | 9.5 to 14.5 | 1,234.56 |

Each design contains five parenthesized figures, three leading negatives, two trailing negatives, three explicit positives, six unsigned amounts and one dash. Amounts may have zero, two or three fractional places. The five controls contain 498 printed digits, 115 decimal or grouping marks, 50 parentheses, 15 plus signs and 30 hyphen-minus glyphs. Of the 30 hyphen-minus glyphs, five denote stand-alone dashes. Parenthesis placement, signs and the printed punctuation matter independently of numeric value. A dash and signed zero remain separate strings.

## Frozen arms

| Mode | Change to ToUnicode | Changed cells out of 100 |
| --- | --- | ---: |
| clean | Control | 0 |
| swap | Exchange comma and period | 85 |
| sign | Exchange plus and minus, replace parentheses with square brackets | 70 |
| erased | Turn all punctuation and signs into spaces | 95 |
| intrusion | Move grouping marks to minus, decimals to plus, minus to decimal and plus to grouping | 95 |
| different | Exchange comma and period on the first face, replace signs and brackets with letters on the second | 78 |
| shift | Shift digits to letters on both faces, exchange comma and period and replace signs and brackets with symbols | 100 |

For the altered files, all printed geometry, page contents and font programs are preserved. Only the mapping destinations and associated PDF stream lengths and offsets can vary. The `truth.json` entries contain the PDF stem, design, mode and a sequence of targets. The rectangle is [left, top, right, bottom] in page points from the upper-left corner. Amount is the printed ASCII string. Metadata is the mapped ASCII string after dropping spaces. Five erased dash cells have empty metadata. Keep these in the denominator. The exact mapping by face, face assignment by target, source font and subset digests, rendered image digests and PDF digests are in `proof.json`.

The 523 changed and 177 unchanged placements include 100 clean controls. The 77 unchanged cells on altered pages measure spillover. Each layout shares values across its seven variants. Size, encoding, convention, layout and font can vary together across designs. These cases measure behavior on selected text-layer interventions. Real-world frequency, non-ASCII signs, currencies, OCR behavior, page rotation, table ownership and signed numeric interpretation require separate evidence.

## Reproduction

Use Python 3.12.16, PyMuPDF 1.26.6, fontTools 4.61.1, pdftoppm 26.05.0 and pdftotext 25.03.0. Set E to this script directory and WRITER to the earlier `digit-audit/synthetic/generate.py` with SHA-256 `df3625f89c1554356ce9ac968680d9bf32f68620ea2f4c7952a3828a421a441e`. Use LF script files and the font files recorded under `/usr/share/fonts/truetype` in the proof. Run from fresh scratch with assertions enabled.

```sh
set -eu
python3 -B "$E/generate.py" "$WRITER" corpus
python3 -B "$E/verify.py" corpus
```

Two independent builds reproduced the PDF bytes, `truth.json` (SHA-256 `6e91b1f224c74f3e493578b4ba1eb094c63a56beb4ee87a8070287fdb5116b2d`) and `proof.json` (SHA-256 `257045429473dc1afef3897ac5cc0024333bbe0f85da1957964b406235a4b425`). The generator checks text in every labelled window with MuPDF and Poppler, requires pixel equality to the control in each renderer at 144 dpi grayscale, and checks for ink in every punctuation interval at 288 dpi. The verifier checks each intended character, including the exact locations of space substitutions in the string, through MuPDF glyph centers and repeats both rendering comparisons. A visual pass inspected the five clean layouts. Give the candidate only the PDFs in `corpus/pdfs`. Keep rendered pages, generated PDFs and extractor outputs outside source control.
