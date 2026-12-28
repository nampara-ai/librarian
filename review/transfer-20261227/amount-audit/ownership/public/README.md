# Independent financial-cell panel

Seven public reports from seven publishers supply 98 distinct visually transcribed amounts. Every report contributes one page and both a clean and altered PDF. The panel includes 15 visibly separated negatives, 35 compact signed values and 48 unsigned cells.

| ID | Publisher | Source page | Wide | Compact | Plain | Layout |
| --- | --- | ---: | ---: | ---: | ---: | --- |
| p003 | Cineteca di Bologna | 29 | 0 | 9 | 5 | Two unruled amount columns, small type |
| p010 | Forum Terzo Settore | 10 | 0 | 3 | 9 | Ruled columns of balances and changes |
| p055 | Sufra NW London | 18 | 0 | 9 | 5 | Parentheses beside transfers and balances, dash placeholders |
| p104 | City of Málaga | 36 | 8 | 1 | 7 | Two budget columns, detached and adjacent minuses on the same line |
| p113 | La Pive | 2 | 0 | 9 | 5 | Vertical rules, decimal commas and space grouping |
| p154 | ASL Nuoro | 46 | 0 | 0 | 12 | Dense grid of positive controls next to separate dash cells |
| p206 | Sandercoop | 1 | 7 | 4 | 5 | Unruled Colombian peso columns with varied sign placement |

## Collection

An independent collector searched public reports for paired columns, negative amounts and printed gaps. URLs and full-report SHA-256 digests were screened against prior cohorts and concurrent work, including 1,052 metadata files. The collector used native punctuation counts, mapped font availability, sign locations and rendered previews to choose the pages. No production code, detector output or model prediction informed selection. Every chosen page stayed in the panel.

Amounts, styles and cell rectangles were read from rendered images. Zoom factors ranged from 1.15 to 5 pixels per PDF point. Native PDF text cross-checks identified a transcription error on p113. An 8x image confirmed the printed string 33 736,86. The normalized label was corrected before the freeze.

Each target stores the complete visible monetary or numeric string with whitespace removed, U+2212 normalized to the ASCII hyphen and all other punctuation preserved. Rectangles are x0, y0, x1, y1 in top-left PDF points and include the sign and digits while excluding neighboring cells. The one-based page field identifies the source PDF page. Each isolated version has one page.

The collector assigned styles visually. The `wide` cells show a minus set apart from the number. The `compact` cells include 26 close minuses and nine parenthesized amounts. The `plain` cells have no sign. A subsequent source-geometry check found 16.10 to 33.26 PDF points between sign and first digit boxes for wide cases and at most 0.075 points for compact cases.

## Reproduction

Use Python 3.12 with PyMuPDF 1.26.6, curl and Poppler pdftoppm 26.05.0 to match the reference run. Place `prepare.py` and `truth.json` together and run these commands from that directory.

```sh
python prepare.py /tmp/owner-panel
cmp proof.json /tmp/owner-panel/proof.json
```

The recipe downloads missing reports over HTTPS, verifies their SHA-256 digests before opening them, and writes `original/<id>.pdf` and `altered/<id>.pdf` under the specified output directory. Cached full reports at `cache/<id>.pdf` under the output directory enable offline reproduction. Versions and platforms can affect output hashes. Poppler warns about font weight on both copies of p055.

## Integrity and interpretation

The injected mapping changes ToUnicode destinations for opening and closing parentheses to J and K, minus and hyphen to Y, comma to tilde, and point to equals. A continuous range can expand to a destination array so that all other characters retain their meanings. The recipe validates the changed mappings, compares other object dictionaries and raw stream bytes and requires the exact visual and transformed strings at every target location.

MuPDF compares the source page and both isolated copies with ICC color management disabled to avoid catalog-profile differences. MuPDF with color management on and Poppler each compare the isolated pair again. Each raster check runs within one renderer at 144 dpi. The proof records common hashes for these checks and individual hashes for each isolated PDF.

The documents are public financial reports with controlled mapping faults. The 15 wide negatives come from two reports, and the parenthesized cases come from one. Interpret performance by publisher and sign style. This small targeted sample cannot estimate naturally occurring mapping error rates.
