# Public financial statements with adjacent signs and empty cells

Seven publishers contributed 335 labeled positions. Of the 276 numbers, 209 are money and 67 are percentages. The remaining 59 marks are standalone dashes. All 38 wide negatives belong to monetary values. The 15 compact negatives include 13 rates and two parenthesized amounts.

| ID | Publisher | Country | PDF page | Wide | Compact | Unsigned | Dashes | Sign to first digit, pt |
| --- | --- | --- | ---: | ---: | ---: | ---: | ---: | --- |
| a110 | CORDEP | Colombia | 16 | 10 | 0 | 49 | 2 | 5.67 to 29.57 |
| a308 | Fundación La Misericordia Internacional del Caribe | Colombia | 4 | 3 | 2 | 11 | 3 | 25.03 to 28.41 |
| a123 | UISALUD | Colombia | 37 | 0 | 0 | 30 | 8 | |
| a245 | Agencia Nacional de Investigación e Innovación | Uruguay | 41 | 0 | 0 | 23 | 31 | |
| a433 | ESE Hospital Local Curumaní Cristian Moreno Pallares | Colombia | 13 | 12 | 0 | 37 | 2 | 9.02 to 25.20 |
| a310 | ACIEM Atlántico | Colombia | 1 | 13 | 13 | 61 | 3 | 4.51 to 12.07 |
| a020 | Associação dos Amigos do Hospital de Clínicas da UFPR | Brazil | 25 | 0 | 0 | 12 | 10 | |

## Marked regions

* a110 covers both cost and expense grids with two years and the change. The first expense row places a standalone dash next to a detached negative.
* a308 covers both columns of the cash flow statement, including a minus before a dollar symbol and a pair of parenthesized negatives. The sign gap includes the intervening currency symbol where present.
* a123 covers the first investments grid, including zero balances, dashes and repeated balances. Four empty short-term fields have no glyphs.
* a245 covers all six columns of Component I of the Industrias Resiliencia table. Several rows alternate dashes with amounts.
* a433 covers the three monetary columns in the operating income grid, including the last row with two negative amounts.
* a310 covers all four columns of the separate analysis grid for current assets through the subtotal. The third column holds monetary changes. The other three columns hold rates. Two spreadsheet error cells fall outside the numeric labels. Each detached negative has a second, compact negative immediately to its right.
* a020 covers both monetary columns from the first project on the page through the total. Ten successive dashes have a positive amount in the next column.

Truth rectangles give left, top, right and bottom in PDF points from the top left of the page. Page numbers are one-based. Preserve punctuation, symbols and parentheses. Remove whitespace and fold a Unicode minus to a hyphen. The labels include every visible number and dash in each marked region. Gaps use the horizontal distance from the right edge of the PDFium sign box to the left edge of the first digit box.

## Independence and limits

An independent collector used public searches and selected pages for neighboring columns, repeated signs, empty cells and varied ruling. The collector saw no predictions on these documents and did not inspect the reader implementation. The host and source SHA-256 screen covered 1,793 available workspace metadata files plus earlier and concurrent panel manifests and source lists. One candidate found in prior discovery metadata was discarded in full. The final seven reports had no matching host or file digest in that screen.

The collector transcribed rendered pages, then checked each position against embedded text, visible MuPDF text traces and PDFium character boxes. On a123, visual reinspection distinguished four empty cells from neighboring dashes. There are 224 distinct printed strings. The 38 detached negatives come from four Colombian reports. Repeated totals, related layouts and country concentration limit generalization. Report by publisher and pair each source page with its fault.

## Reproduction

Use Python 3.12, PyMuPDF 1.26.6, Pillow, curl and Poppler pdftoppm 26.05.0. Run from the directory containing the committed truth and proof.

```sh
python3 -B prepare.py /tmp/aperture-replay
cmp proof.json /tmp/aperture-replay/proof.json
```

For offline use place each full report at `cache/ID.pdf` inside the output directory before running. The recipe pins the truth and PDF digests. The locked replay reproduced proof.json byte for byte.

The fault changes ToUnicode destinations for periods, commas, minus signs and parentheses, adding a WinAnsi-based mapping to supported simple fonts that lacked one. It changes 326 labels. Eight unsigned integer rates and one unsigned integer amount lack affected punctuation. Full-page text checks enforce the exact substitution and page content streams retain their hashes. Original and altered pages match pixel for pixel at 144 dpi in MuPDF with color management enabled and disabled and in Poppler. With color management disabled, isolating the page from the full report changes RGB channels by at most 3/255 on a245, 4/255 on a433 and 2/255 on a020. The remaining four pages match the full-report renders exactly.
