# Brunel | Reading ruled columns in scanned pages

The experimental reader locates fields from ink and associates the original OCR words with them. Across 20 fresh full-page table scans, 27 of 652 marked nonblank fields had the exact printed value in the existing table output. The pixel boxes placed 202 exact values using the same OCR. A preview with all eleven marked suggestions applied had 211 exact values. Two suggested edits were wrong. Use the locations and both readings for human review. The ordinary parser and its outputs stay unchanged.

## Running the reader

Use an upright, opaque, single-page PNG and an existing local OCR setup. The parse command checks for PDFium even on a PNG. Set `PDFIUM` to the path of the shared library or omit `--pdfium "$PDFIUM"` if the engine is already installed in Librarian. Run these commands from the source checkout with fresh output directories, substituting your paths.

```sh
mkdir before reviews
librarian parse page.png --ocr --words --pdfium "$PDFIUM" -o before
cargo run --release -p librarian-native --example ruled_review -- page.png before/page.layout.json eng > reviews/page.json
```

The final argument is the Tesseract language. It defaults to `eng`. The example verifies the BLAKE3 source digest, one page, OCR origin and matching proportions. Each input file is limited to 64 MiB. The image limit is 12,000 pixels per side and 40 million pixels in total. The word limit is 20,000. The caller of the [library functions](../crates/librarian-native/src/ocr/ruled.rs) supplies the matching grayscale image and page directly.

- `locate` needs the initial words and performs no OCR. It returns up to 5,000 cells. Each box has a panel identifier (`group`) and zero-based local `row` and `col`. Identifiers can have gaps. Both `rect` and optional `ink` use source pixels, with left and top inclusive and right and bottom exclusive. The `words` array indexes the original page words in order of horizontal center. A word can belong to at most one returned field.
- `review` also calls local Tesseract on selected crops. The JSON contains `attempted`, both `readings` including text, confidence and coverage, and a nullable `proposal`. A missing reading may have empty text. Inspect the source even when both readings agree. The reader never edits the input words or feeds a suggestion into a later decision.

## How the geometry works

The [grid search](../crates/librarian-native/src/ocr/ruled/grid.rs) traces narrow dark strokes through 24-pixel strips. It tolerates gaps and lateral drift. Light margins and sustained ink help reject repeated digit stems. Between two strong dividers it looks for a weaker stroke along their shared slope. This check matters when a faded rule would let two numbers enter one crop.

Three or more vertical strokes define at least two interior columns. Simultaneous ink in multiple columns, corrected for tilt, defines the rows. The search requires at least four row bands. A panel needs numeric support from the original OCR in at least three rows and two columns. A single missing word can still have a box. Open outer edges, borderless tables, a completely lost first reading and complex spanning headers remain outside the intended use.

The reader selects cells with ink and a missing word, low confidence, unrecognized numeric text or ink extending past word bounds. It skips extreme shapes and wide gaps. It prioritizes omissions and caps the queue at 256 fields. Each [batch](../crates/librarian-native/src/ocr/ruled/strips.rs) contains up to 64 crops, each rendered at two heights, grayscale at 26 pixels and thresholded at 32. One Tesseract invocation per batch uses page segmentation mode 6 and a 30-second timeout. Position on the sheet associates the result with its original field even when another line disappears.

A proposal requires identical text, coverage in both views, minimum confidence 0.65 and numeric syntax. Existing marks retain their character and position when present. For a missing value with separators or at least four digits, at least three eligible high-confidence original values in that column must agree on separator glyphs and positions from the right. A contradiction vetoes the proposal. These checks can withhold correct values in sparse or mixed-format columns.

## Trial design

The input was the full page of each scan. The samples were hand-transcribed rectangles selected from the sources independently of reader output. No benchmark fixtures or reference extractions entered the experiment. Source scans, answer keys and raw outputs stay outside Git. Each source image had a distinct SHA-256. The layout and review digests had to match its bytes.

The first six development scans contained 402 marked fields, including 368 nonblank. A development key had a six-pixel vertical offset corrected from the visible source before reread scoring. The first reader made 58 suggestions on marked fields, including five decimal points substituted for commas and one join across a damaged divider. After adding the separator and divider checks, it located 310 fields and made 42 correct suggestions with zero wrong suggestions on those pages. This is development evidence.

We froze the reader and primary scorer before scoring the holdout. Each key was fixed before scoring its panel. The original parser was `d1b19bb` with English Tesseract 5.5.0, `--ocr --words` and two parser jobs. The two rereads use the same engine. The secondary diagnostics were added after the initial holdout. The reader and primary score stayed fixed.

## First holdout

| Sample | Pages | Located / marked | Nonblank | Original words exact in boxes | Preview exact | Correct / suggested |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Census | 6 | 112 / 196 | 196 | 17 | 17 | 0 / 1 |
| Technical and farm | 4 | 45 / 80 | 80 | 11 | 11 | 0 / 0 |
| Banking | 5 | 215 / 224 | 216 | 127 | 131 | 4 / 4 |
| Total | 15 | 372 / 500 | 492 | 155 | 159 | 4 / 5 |

The reader found panels on 14 of 15 table pages. It returned zero cells on ten control scans. On the 15 table pages it returned 3,482 cells, reread 1,689 and suggested 155 edits. The marked subset included 221 rereads and five suggestions. The other 150 suggestions are unscored. All four gains came from two banking pages. Three recovered missing values and one corrected an existing reading. No exact value was lost. None of eight marked blanks received a proposal. These samples measure local fields. They give no full-table, header association or corpus-wide accuracy estimate.

The [primary score](../tools/bench/ruled_review.py) requires a unique detected box with each center inside the other box and at least half of the larger extent covered on each axis. Every nonblank reference field stays in the denominator. Text comparison removes whitespace and preserves every digit, sign and separator. The preview uses the proposal when present. A separate center-only check requires exactly one nonempty output centered in the marked rectangle with the correct text. Applied identically to the original tables, pixel boxes and preview, this yielded 25, 155 and 159 matches respectively.

The [secondary diagnostics](../tools/bench/ruled_diagnostics.py) check all pairs of nonblank fields on each page. Shared rows require vertical overlap of at least 60% of the larger height. Shared columns use the same rule on width. Both boxes were located for 467 of 692 row pairs and 1,695 of 2,161 column pairs. Every located pair shared the expected panel and axis and had the correct order. These pairs share fields and are statistically dependent. A separate ownership audit initially sorted words by left edge, which changed the order in 17 of 3,482 cells. Sorting by center as the reader does reproduced every word index. This audit did not change the score.

Two rereads agreed on a changed, nonempty value 116 times in the marked sample. Of those, 83 were correct and 33 were wrong. The checks withheld 79 correct and 32 wrong readings, including six changes to already exact values. The remaining error and the cost of withholding 79 useful candidates justify a separate check of the original printed characters before automatic use.

The median time for the optimized pixel search alone was 27.4 ms across the 31 development and first holdout pages. Each page contributed the median of three passes on decoded grayscale pixels. Median page size was 4.22 million pixels. This excludes image loading, word assignment and OCR. The complete unoptimized review example took 11.6 seconds median on the 15 table pages under shared load, excluding the first parse. No dependency or model was added.

## Independent confirmation

A second transcriber sampled the first four numeric columns and first eight body rows of five consecutive pages from a different source. The images preserve the original scan strips at native size. All 160 marked fields contained values. The answer key was locked locally before scoring.

The reader located 160 of 160 marked fields. Every one of the 240 tested row pairs and 560 column pairs kept its order. The center-only comparison found two exact values in the original tables, 47 with the original words in pixel boxes and 52 in the preview. The primary score also gave 47 and 52. Of 111 marked fields selected for a reread, six received a proposal. One recovered an omission, four repaired a reading and one was wrong. The original value in the last field was already wrong. These gains occurred on two pages. The checks withheld 32 correct and 12 wrong agreements, protecting two exact originals. Across the five full pages the reader proposed 98 changes. The other 92 remain unscored.

Across both full-page holdouts the primary test located 532 of 660 marked boxes. Four of nine correct proposals recovered omissions. Five corrected existing readings. All nine gains came from four pages. The preview still missed 441 of 652 printed values. Of 253 proposals across the full pages, 242 fell outside the sample and remain unscored. The ten control pages had zero proposals.

## Checking wide gaps

The targeted regression test exposed a separate width issue after the full-page reader was frozen. A break in a vertical stroke left two strong boundaries more than a third of a page apart on a tight crop. The first grouping step rejected that gap before searching for the weaker stroke. The revised search retries when the initial geometry yields no panel. It requires an additional measured divider within the panel and reapplies the width limit to every resulting interval. The regression also removes the divider completely to check that the reader abstains.

The original and revised searches returned identical panel order, row, column, rectangle and ink bounds for all 9,701 candidate boxes on the 36 full pages, including development and controls. This comparison exercised the grid stage before the numeric support checks. The word assignment and reread code did not change.

A separate test used three new, tight crops of four columns and 12 rows from a different volume. Each crop preserved its original pixels. We marked the first eight rows in each crop before scoring. Both grid versions returned the same 144 candidate boxes. The numeric support check retained two panels, leaving 64 of 96 marked fields. The original words in those boxes gave 60 exact values. Both marked proposals recovered missing values for a preview score of 62. The crop samples are separate from the full pages.

For a controlled stress test, we used the original detected middle divider in each crop. In memory we whitened a nine-pixel stripe along the middle 40% of its height. The first grid search returned zero boxes. The revised search recovered all 144 at the original row and column with every edge within three pixels. Erasing the entire divider gave zero boxes in both searches. This test compares geometry against the untouched crops. Its counts exclude OCR and the numeric support check.

## Integration

The [existing numeric column reader](BRUNEL_COLUMNS.md) and [split amount checks](BRUNEL_FRAGMENTS.md) still run on the first pass. The new source example exposes a separate result. Root's embedded-font work at `685858d` can tie a PDF character to a font glyph. Kepler's checks at `7e14067` track the physical support for detached signs. For image-only pages, repeated original glyphs on the same page could provide independent evidence for or against a suggested digit. A future trial should freeze that check on new sources and measure the correct readings it retains along with every wrong acceptance.

## Repeating the measurement on new material

Use Python 3.10 or newer with `blake3`. Make a private JSON array of objects with `file` (a PNG basename), `sha256` of those bytes and `cells` (a list of `[left, top, right, bottom, text]` in source pixels). Use the empty string for a blank and an empty list for a control page. Keep each page once. Freeze the reader and keys before looking at results. Use matching stems for `images/page.png`, `before/page.layout.json` and `reviews/page.json`.

```sh
python3 tools/bench/ruled_review.py key.json images before reviews
python3 tools/bench/ruled_diagnostics.py key.json images before reviews
```

## Source inventory

All page numbers below are one-based PDF positions. Retire these sources from future blind tests.

- Development used the [February 1929 Federal Reserve Bulletin](https://fraser.stlouisfed.org/files/docs/publications/FRB/1920s/frb_021929.pdf) pages 24, 31, 64 and 68, [1982 IRS instructions](https://www.irs.gov/pub/irs-prior/i1040--1982.pdf) page 37 and the [1947 Congressional Record](https://www.govinfo.gov/content/pkg/GPO-CRECB-1947-pt8/pdf/GPO-CRECB-1947-pt8-3-2.pdf) page 5.
- The first holdout used the Census Statistical Abstract for [1920](https://www2.census.gov/library/publications/1921/compendia/statab/43ed/1920-08.pdf) pages 1, 2 and 3 and [1962](https://www2.census.gov/library/publications/1962/compendia/statab/83ed/1962-03.pdf) pages 68, 75 and 78, [Copper Wire Tables](https://nvlpubs.nist.gov/nistpubs/Legacy/circ/nbscircular31e4.pdf) pages 19, 25 and 26, [Food Costs and Farm Prices](https://www.govinfo.gov/content/pkg/CPRT-89HPRT67997/pdf/CPRT-89HPRT67997.pdf) page 43 and the [1905 Comptroller of the Currency report](https://fraser.stlouisfed.org/files/docs/publications/comp/1900s/1905/compcurr_1905.pdf) pages 37, 110, 225, 422 and 504.
- Controls used the [Statutes at Large](https://www.govinfo.gov/content/pkg/STATUTE-1/pdf/STATUTE-1-Pg1.pdf) pages 1 and 3, [5 U.S. 137](https://tile.loc.gov/storage-services/service/ll/usrep/usrep005/usrep005137/usrep005137.pdf) pages 1 and 2, [347 U.S. 483](https://tile.loc.gov/storage-services/service/ll/usrep/usrep347/usrep347483/usrep347483.pdf) page 4, [US174465](https://patentimages.storage.googleapis.com/10/ab/a3/b4f5c6e5826640/US174465.pdf) pages 1, 2 and 3 and [US223898](https://patentimages.storage.googleapis.com/d4/9b/62/aac68f7e65536c/US223898.pdf) pages 1 and 4.
- Confirmation used [Vital Statistics of the United States, 1985, Mortality](https://www.cdc.gov/nchs/data/vsus/mort85_2a.pdf) pages 15 through 19.
- The narrow crops used [Vital Statistics of the United States, 1981, Natality](https://www.cdc.gov/nchs/data/vsus/nat81_1.pdf) pages 18, 19 and 20.
