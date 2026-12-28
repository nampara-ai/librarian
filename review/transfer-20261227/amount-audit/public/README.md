# Financial punctuation transfer check

Six external financial reports contribute one page each. Each page supplies 16 distinct complete cell strings. The 96 labels include 28 parenthesized values, 13 leading negatives, and 55 positive or zero values. Of the 66 cells with both kinds of separator, 41 have a decimal comma and 25 a decimal point. Another 21 cells have commas alone, seven have points alone and two are grouped by parentheses alone.

## Reproduction

Keep `prepare.py` alongside `truth.json`. With Python 3.12, PyMuPDF 1.26.6, curl, and Poppler pdftoppm 26.05.0, run the following from this directory.

```sh
python prepare.py /tmp/sign-pairs
cmp proof.json /tmp/sign-pairs/proof.json
```

Place previously acquired full reports at `/tmp/sign-pairs/cache/<id>.pdf` for offline use. Missing files are fetched via HTTPS. The script verifies each report against the SHA-256 in `truth.json` before opening it, and writes isolated pages to `original` and `altered`. Page numbers in the truth file identify one-based source PDF pages. Both isolated versions use page one. Version or platform differences may change byte or pixel digests. Poppler emits an invalid font weight warning on both copies of p029.

## Selection and labels

The independent collector searched publisher sites for public accounts and reviewed page candidates using native punctuation counts, font mapping availability and rendered previews. The sample intentionally favors readable financial tables, negative signs and both separator conventions. Hosts and report SHA-256 digests were screened against previous evaluation metadata including the repository review tree, preexisting external cohorts and the concurrent controls. The sample cannot establish uniqueness of every underlying font or layout.

The collector read the amounts and cell locations directly from rendered images at 1.15 pixels per PDF point. Each top-left rectangle uses PDF points in x0, y0, x1, y1 order. Currency symbols lie outside those rectangles. Ignore whitespace and normalize U+2212 to ASCII hyphen. Preserve every other visible character, including parentheses, group separators, trailing zeros and decimal places. The collector froze the visual labels and cross-checked them against the original PDF text at each location before any detector run. The collector used no production code or predictions.

## Paired challenge

A uniform change to existing ToUnicode destination entries exchanges comma and point, maps opening and closing parentheses to adjacent letters L and M, and maps hyphen and minus to X. Adjacent letters keep sequential destination ranges representable. Each mapped font receives the same change across the whole isolated page, including prose. The script verifies unchanged raw streams and object dictionaries outside the changed ToUnicode streams. Each selected amount must extract exactly as transcribed on the original and exactly as transformed on the altered page.

The proof includes the source-page and paired RGB digest from MuPDF at 144 dpi, and a separate paired PPM digest from Poppler at 144 dpi. Each comparison runs within the same renderer. The source report digests live in `truth.json`. Publication requires the recipe, truth and proof files only.

The report pages are real. The extraction defects are injected. These pairs measure targeted punctuation recovery and clean-page stability. They do not measure the prevalence of naturally damaged PDF encodings. Most cells combine several changes, so diagnose individual symbol errors separately. The fixed mapping and shared page fonts can correlate outcomes within and across cells. Report per-publisher results and reserve a fresh cohort after tuning.
