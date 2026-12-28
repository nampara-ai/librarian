# Detached monetary signs in five Colombian reports

This panel covers 339 visible entries in 102 rows. It includes 54 detached negatives, six compact negatives, 223 unsigned values and 56 standalone dashes. Fourteen rows carry multiple detached signs. Eleven place them in adjacent columns. The 54 detached negatives have 45 distinct printed values. Count each intact page and its damaged copy as one paired observation.

| ID | Issuer | PDF page | Entries | Wide | Compact | Unsigned | Dash | Wide gap in pt |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | --- |
| p420 | I.E. Capilla del Rosario | 11 | 88 | 9 | 0 | 64 | 15 | 16.35 to 20.64 |
| p422 | Wound Clinic SAS | 11 | 95 | 8 | 5 | 80 | 2 | 29.10 to 51.56 |
| b133 | Eusalud S.A. | 39 | 16 | 12 | 0 | 4 | 0 | 12.63 to 30.71 |
| p439 | Fundación IDEAL | 27 | 48 | 5 | 1 | 35 | 7 | 14.23 to 18.80 |
| p436 | INDETUR | 4 | 92 | 20 | 0 | 40 | 32 | 28.24 to 39.26 |

## Scope and independence

The collector selected pages for visible sign separation, neighboring columns, sparsity, stacked grids and reproducible mapping faults. The source pool came from earlier public report discovery. Earlier pairing checks covered p420 page 12, p422 page 3 and p436 page 4. All five selected sources were ungraded in the available panel records. A case-insensitive literal search for each full URL, normalized hostname and source digest found zero matches in tracked text at 359ffd5e7d03b8883186eef26232bf4f6be748ab. The collector used no reader predictions or reader implementation during selection or transcription.

Report results by issuer and sign class. These five issuers share one country and language. Repeated totals and 48 literal zeros on p420 can dominate pooled accuracy. The full panel has 187 distinct printed strings. Of the 283 numeric values, 39 carry a percent sign and 12 additional zeros appear under a percentage heading.

## Marked regions

* p420 includes all four columns of three grids, with two six-row blocks of zeros, three successive rows of three signed money amounts and seven rows of transfer details.
* p422 covers both receivable grids, including compact negative rates beside wide monetary changes. Exclude the NA cell, section headings and two blank fields in the last row.
* b133 starts at the gross total above accumulated depreciation. It includes both years, five depreciation lines, the depreciation totals and the net balances. The left marks align under each year's amount area. Subtracting depreciation totals from the gross totals yields the two printed net balances.
* p439 includes both liability tables and the combined total, covering currency symbols, a decimal comma, standalone dashes and changes.
* p436 covers all three money columns from public services through the final closing entry. Seven empty first-column fields have no glyph. The last three rows each put two detached negatives around a positive value.

Truth uses one-based source pages and half-open rectangles in PDF points from the top left. Remove spaces, fold the Unicode minus to a hyphen and retain all other punctuation and symbols. Mark physically empty fields by omission. Preserve printed arithmetic discrepancies. For example, the p422 client balance row prints a change of 2,144,288,743 alongside 5,827,420,277 and 4,077,063,977. Those balances differ by 1,750,356,300.

Each wide label has a minus followed by empty space and a digit. Gap measures the PDFium sign box's right edge to the first digit's left edge. Replay enforces a 12 pt minimum across this selected group. The single signed currency cluster on p439 is compact. Its minus sits 0.57 pt from the dollar symbol and 7.41 pt from the first digit. The other compact signs precede percentages.

## Reproduction

The collector compared rendered crops with the transcriptions and checked the source text, painted MuPDF traces and PDFium character boxes. The recipe repeats all three checks on each isolated page and its altered copy. It verifies source digests, content streams, font changes and the exact full-page text substitution. It mutates ToUnicode destinations for periods, commas, minus signs and parentheses. Affected simple fonts without a mapping receive a WinAnsi-based ToUnicode stream. The fault changes 267 entries. All 48 bare zeros and 24 unsigned integer rates keep their strings.

At 144 dpi, the paired RGB images match exactly in MuPDF with color management on and off and in Poppler. With color management off, p420's isolated page has a maximum RGB channel difference of 2/255 from the source render. The other four match exactly.

Use Python 3.12, PyMuPDF 1.26.6, pypdfium2 5.13.0 with PDFium 153.0.7999.0, Pillow, curl and Poppler pdftoppm 26.05.0. The locked replay downloaded fresh copies of all five reports and reproduced the proof byte for byte. For offline replay put the original reports in the output directory under `cache/ID.pdf`. Run from this directory.

```sh
sha256sum -c SHA256SUMS
python3 -B prepare.py /tmp/detached-replay
cmp proof.json /tmp/detached-replay/proof.json
```
