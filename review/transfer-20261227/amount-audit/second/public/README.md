# Second independent punctuation challenge

Five fresh public financial reports contribute one page each, with 73 distinct complete cell strings. Eight values have an explicit minus and eight have parentheses. Four of the negatives have substantial horizontal space between the sign and the number. The other 57 values are unsigned. The set includes 24 cells with comma grouping and a decimal point, 23 with point grouping and a decimal comma, 14 with commas alone, 11 with points alone, and one with parentheses and no separator.

## Reproduction

Keep `prepare.py` beside `truth.json`. The reference run used Python 3.12, PyMuPDF 1.26.6, curl and Poppler pdftoppm 26.05.0. From this directory run

```sh
python prepare.py /tmp/sign-next
cmp proof.json /tmp/sign-next/proof.json
```

For offline use put each full report at `/tmp/sign-next/cache/<id>.pdf`. Missing files are fetched via HTTPS. The script verifies source SHA-256 digests before parsing and writes paired single-page PDFs to `original` and `altered`. Digests of emitted PDFs and rendered pixels can vary across software versions or platforms.

## Selection and scoring

An independent collector searched public reports for accounting tables and screened on punctuation counts, available ToUnicode maps and readable previews. Source domains and SHA-256 digests had zero matches in 895 metadata files checked, including previous punctuation cohorts. Neither production code nor predictions entered selection. All five chosen pages remained in the test.

The collector read the values and rectangles from rendered pages and checked transcription against text at those locations. Previews used 1.15 pixels per PDF point, with a 3x detail view for p012. The `page` field in `truth.json` identifies the one-based page in the complete source. Both isolated versions use page one. Rectangles use PDF points from the top left in x0, y0, x1, y1 order. Currency symbols sit outside the rectangles. Score each complete string after stripping whitespace and normalizing U+2212 to ASCII hyphen. Keep all punctuation, parentheses and trailing zeros. Include signs even where a full column gap separates them from the digits.

## Integrity and limits

The fixed transform changes existing ToUnicode destinations across each whole page. Opening and closing parentheses become F and G, hyphen and minus become Z, comma becomes a semicolon, and point becomes a colon. Adjacent letters preserve sequential destination ranges. The script checks the dictionaries and raw stream bytes of every object outside those ToUnicode streams and validates each changed stream. Every label must extract exactly as transcribed from the isolated original and exactly as transformed from the altered copy.

For each pair the script compares RGB pixels rendered at 144 dpi, first with MuPDF and independently with Poppler. MuPDF additionally compares the isolated page to its full-report source. The proof records the common digest for each check, the two PDF digests and the changed ToUnicode object numbers.

The reports are real and the faults are injected. These five pages support a targeted transfer test across a new punctuation substitution pattern. Cells on a page can share fonts and templates. Report outcomes by publisher and avoid extrapolating a natural corruption rate from this sample. Reserve a fresh set if these results guide changes to the detector.
