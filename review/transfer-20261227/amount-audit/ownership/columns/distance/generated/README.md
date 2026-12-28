# Amounts with variable gaps

Seed 3924687140071. This authored panel contains five intact one-page statements and 180 cells. Each sheet uses a 12 by 3 table with 33 monetary values and three lone hyphens meaning zero. Each amount has a seven-digit integer part and two decimal places. All 165 magnitudes are distinct. No earlier six-digit source magnitude can coincide.

| Design | Font | Grouping | Layout |
| --- | --- | --- | --- |
| Copper | DejaVu Sans Mono | ASCII spaces, decimal comma | Ruled |
| Estuary | Liberation Serif | Comma groups, decimal point | Ruled |
| Packets | Noto Serif | Separately positioned groups, decimal comma | Ruled |
| Wheat | DejaVu Sans | Comma groups, decimal point | Shaded |
| Depot | Noto Sans Mono | ASCII spaces, decimal comma | Shaded |

Every design uses each style three times. Controls include plain numbers, inline negatives, compact currency and zero dashes. Other rows move signs to the far left or right, separate a currency from a sign or number, place a currency after the digits, or spread a negative, currency and magnitude across one cell. Digit grouping and layouts vary across sheets. Comparisons are descriptive because typeface and geometry also change.

Use the PDFs alone for inference. In truth.json the amount field preserves sign order and currency. ASCII spaces are removed for comparison. The parts arrays in proof.json retain exact text and coordinates for each drawn run. Cell and rect use left, top, right and bottom in points from the page top left. Keep currency-only omissions, sign errors, partial reads and multiple reads separate. A zero placeholder belongs to its own allocated cell.

Use Python 3.12.16, PyMuPDF 1.26.6, pypdfium2 and pdftoppm 26.05.0. Fonts are recorded in proof.json relative to /usr/share/fonts/truetype. Set E to this directory.

```sh
python3 -B "$E/generate.py" corpus
python3 -B "$E/verify.py" corpus
python3 -B "$E/grade.py" BEFORE_DIR AFTER_DIR result.json
```

The grader uses the PDF inventory beside its script. Each supplied report directory contains one JSON per PDF. Verification checks both inventories, document and raster hashes, source text and positions in PDFium and MuPDF, digit and punctuation ink, and numeric uniqueness. The generator reproduced all files byte for byte. No new reader results were used in authoring.
