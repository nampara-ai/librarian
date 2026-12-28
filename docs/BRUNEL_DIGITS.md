# Brunel | Checking a withheld number against the page

The earlier [pixel review](BRUNEL_PIXELS.md) withheld 111 correct pairs and 44 wrong pairs of crop readings in 20 table scans. **None of the 111 cleared every check.** Two had visual support for every character and 19 had partial support. Five incorrect pairs also had partial support. Preserve the holds. Treat this as a retrospective check on a retired set.

I instrumented the frozen code to assign one blocking reason to each of the 111. These are counts of the first failed check. They do not predict how many values would survive the remaining checks.

| First limit encountered | Correct pairs |
| --- | ---: |
| Unsupported spelling or length | 14 |
| Insufficient crop confidence | 2 |
| Original sign or unit | 5 |
| Segmentation veto or wrong character count | 16 |
| Fewer than eight digit classes after excluding the target row | 25 |
| A visual digit contradicted the crop readings | 7 |
| Too few supporting examples for a trace | 21 |
| Partial support | 19 |
| All glyphs supported, original text still conflicts | 1 |
| All glyphs supported, insufficient column evidence | 1 |

Scarce training examples recur on the new material. Outside development, 46 correct and eight wrong pairs encountered the eight-class limit. More examples from other rows of the same page could help. Keep the target row out of training and measure wrong agreements alongside gains.

## Inspecting one page

Run from a checkout with local Tesseract and an upright opaque PNG. Use the same image in both commands. See the pixel review for input limits and the PDFium setup.

```sh
mkdir before reviews
librarian parse page.png --ocr --words --pdfium "$PDFIUM" -o before
cargo run --release -p librarian-native --example ruled_review -- page.png before/page.layout.json eng > reviews/page.json
```

The [example](../crates/librarian-native/examples/ruled_review.rs) calls `ocr::ruled::review_with_digits`. The ordinary parser, `locate`, `review`, the OCR words and each cell's `proposal` stay unchanged. The new top-level `page_matches` array carries evidence for a human reviewer.

- `cell` indexes the original `cells` array. Both existing crop reads agree on a changed string and the original review withheld its proposal. Inspect the coverage and confidence of both reads.
- `glyphs` follows the characters of that string from left to right. Each non-null item records a pixel rectangle and two examples. Every example is a pair of zero-based indices into the cell array and the sole source word's characters. The right and bottom coordinates are exclusive. A null position has insufficient support.
- `text` gives a complete candidate for inspection. Always compare it with the original scan, including marks just outside the crop.
- `held` gives a blocking reason. These entries omit `text`. A reviewer can filter for `"held" in entry and all(entry["glyphs"])` to inspect values with visual support for every character and a remaining conflict. The reasons are `column` for insufficient column support, `original` for conflicting original spelling or punctuation, `confidence` for a confident original and `incomplete` for an unresolved character. The first applicable reason wins.

## How it works

The [reader](../crates/librarian-native/src/ocr/ruled/digits.rs) builds a temporary alphabet from single original words with confidence at least 0.85. It uses unsigned numbers of up to 16 characters, including periods and commas. It segments ink columns and searches for low-ink cuts through touching digits using the print height. Segmentation runs without access to the expected string. For training, the number of pieces and relative heights must fit the first-pass label. For the target, the full ink crop must produce the expected count. A low isolated dot that could be a decimal point blocks the read.

Each character retains its height, aspect ratio and a 256-bit silhouette. Height differences above 30% or aspect differences above 40% exclude a comparison. The target row and all rows overlapping it vertically are excluded before taking up to 128 examples per class. At least eight digit classes must be present in that pool. Each winner needs a second close example on another non-overlapping row. The reader checks distance and separation from the nearest compatible competing label. Some labels may have no physically compatible samples. One unopposed class can win if both distance checks pass. The reader adds no OCR calls, model files, dependencies or cross-page state.

A disagreement between visual recognition and either crop reading discards the trace. Partial traces require at least two backed digits covering at least half the positions. At least one crop confidence must reach 0.65. An original sign, parenthesis, recognized currency mark or percent symbol vetoes the check. A change in separators, a conflicting high-confidence original or an unsupported column pattern for a missing amount keeps the reading on hold. A single vertical bar, square bracket or brace beside otherwise identical text can qualify as a printed boundary if the OCR box crosses the measured edge and the stroke covers at least 90% of an extended vertical interval.

Two rows can share the same systematic OCR error. A crop can miss a sign, footnote or faint separator. A visual match checks the printed characters inside the crop. The reviewer still needs to check ownership, units, decimal scale and surrounding ink.

## How to repeat the comparison

Keep layouts and the original review JSON from `124e917` in separate directories. Run both readers on the same full-page inputs with the same OCR settings. Use fresh private hand labels and the [pixel review key format](BRUNEL_PIXELS.md). Use Python 3.10 or later with `blake3` and Pillow installed.

```sh
python3 tools/bench/ruled_digits.py KEY IMAGES LAYOUTS ORIGINAL REVIEWS
```

The [auditor](../tools/bench/ruled_digits.py) checks input digests, original word ownership and equality of the full prior JSON after removing `page_matches`. It checks references, distinct rows, crop bounds, character offsets, support counts and the original and column constraints. Replay the reader to verify the actual pixel decisions, including the classifier margins. The auditor independently measures rule continuity on the original pixels. Keep the original and new folders independent.

Only a uniquely aligned field contributes to the comparison. Use the original alignment rule with both centers inside the other box and at least half the larger extent overlapping on each axis. Exact text ignores whitespace and preserves punctuation. A withheld pair consists of two identical nonempty changed readings with no prior proposal. The `partial_*` and `full_held_*` counts score the **whole pair** against the transcription. `marked_matches` counts text candidates in the marked area. `page_matches` counts text candidates across entire pages. Unmarked candidates have unknown accuracy. `preview_exact` simulates applying the new text candidates after the old proposals. The parser applies none of them.

The full-page counters `attempted`, `gray_nonempty`, `binary_nonempty` and `nonempty_pairs` expose loss before comparison. In particular, two empty reads cannot count as agreement.

## Trials on fresh scans

I kept the parser and baseline review at `124e917`, used local English Tesseract 5.5.0 and scored full-page PNGs against privately hand-keyed regions. The keying work used separate readers without access to experiment outputs. The source texts and private labels stayed outside the code. SHA-256 checks distinguished the 57 new image files from one another and from all 39 images in the previous trial. Related issues, adjacent pages and fields on one page are correlated. These measurements describe the marked areas. They cannot establish general accuracy on documents from other sources.

I kept the development results, successive trials and later replays separate. The number of marked preview gains below excludes all held items. Each gain was correct in the marked sample. No new marked candidate changed a sign, filled a labeled blank or displaced an exact value. There were 124 further text candidates outside the original labels. I audited those crops separately below.

| Final reader replay | Marks | Located | Withheld pairs right / wrong | New correct / wrong | Fully supported and held right / wrong | Partial right / wrong | Exact before / preview |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Development, 11 pages | 620 | 415 | 46 / 12 | 19 / 0 | 10 / 0 | 4 / 0 | 278 / 297 |
| First trial, 21 tables and 8 controls | 1,533 | 1,047 | 188 / 71 | 3 / 0 | 35 / 0 | 25 / 1 | 399 / 402 |
| Second trial, 14 pages | 966 | 620 | 52 / 26 | 3 / 0 | 14 / 0 | 17 / 8 | 276 / 279 |
| Final trial, 3 pages | 213 | 86 | 37 / 3 | 0 / 0 | 3 / 0 | 10 / 0 | 18 / 18 |

1. The first version produced eight extra correct readings on seven development pages. All eight came from one page. On the first unseen trial it produced three correct readings on three FDIC pages and no errors among the marked fields. All eight controls stayed empty. The prior review's own proposals still included two errors, one on an originally correct value.
2. Aggregate failure counts motivated reporting character evidence even on blocked entries. I allowed a physically verified printed divider attached to an otherwise unchanged number. I used four additional development pages for this work. The earlier sets became replays. The second frozen version added four correct readings across three education pages on the next 14 scans. All five railway scans yielded zero located fields. On four Canadian scans, 262 of 282 marked fields were located and the two rereads never agreed on any nonempty string.
3. Code review identified a faint single-column dot at either crop edge as a possible decimal point. The final veto cost three correct development readings and one correct education reading. I retained it to protect the scale of amounts. The three Social Security scans were acquired for the final check. The 37 correct withheld pairs included three with complete support and a separate hold. This last trial produced **zero** new text candidates.
4. Across the 46 pages outside development, six of 277 correct withheld pairs reached the preview. All 100 wrong pairs stayed out. A further 52 correct pairs had complete visual support and a separate hold. Nine wrong pairs had partial support. These totals mix replays with unseen data. Evaluate any future decision to lift holds on a new publication.

### Sources

The numbers below are one-based PDF positions. Fields were transcribed in contiguous regions, with literal signs and separators where legible. The five railway scans include a difficult 1903 page. Two education scans were turned upright. The Canadian transcription used commas for faded thousands separators and cross-checked ambiguous digits against earlier issues. Page 13 carries additional transcription uncertainty. The Social Security sample includes 41 signed leading-dot decimals, with signs keyed as ASCII plus or minus. Two pages cover overlapping dates with some revised amounts. Different sources use dashes or dotted leaders for blanks. The evaluator preserves each key's convention.

- Development used [BLS Bulletin 125](https://fraser.stlouisfed.org/files/docs/publications/bls/bls_0125_1913.pdf) pp. 10, 14, 15, [Highway Statistics](https://rosap.ntl.bts.gov/view/dot/8309/dot_8309_DS1.pdf) pp. 8, 9, 11, 12 and [Survey of Current Business](https://fraser.stlouisfed.org/files/docs/publications/SCB/1920-29/SCB_081928.pdf) pp. 70, 71, 104, 109.
- The first trial used the [1942 FDIC report](https://fraser.stlouisfed.org/files/docs/publications/fdic/fdic_ar_1942.pdf) pp. 76 to 80, the [1890 Treasury report](https://fraser.stlouisfed.org/files/docs/publications/treasar/AR_TREASURY_1890.pdf) pp. 201, 202, 225 to 228, [1940 agriculture](https://www2.census.gov/library/publications/decennial/1940/agriculture/1940-census-agriculture-vol-3-chapter-08.pdf) pp. 9 to 13 and [1950 population](https://www2.census.gov/library/publications/decennial/1950/population-volume-2/21983999v2p1ch3.pdf) pp. 40 to 44. The controls were US patents 751702 and 821393 pp. 1 to 3 each and [Congressional Record](https://www.govinfo.gov/content/pkg/GPO-CRECB-1932-pt10-v75/pdf/GPO-CRECB-1932-pt10-v75-7-1.pdf) pp. 2 and 3.
- The second trial used [federal education statistics](https://files.eric.ed.gov/fulltext/ED621952.pdf) pp. 169 to 173, the [Canadian Monthly Review of Business Statistics](https://publications.gc.ca/collections/collection_2017/statcan/11-003/CS11-003-10-12.pdf) pp. 12, 13, 14, 26 and the Commercial and Financial Chronicle issues [1901-12-14](https://fraser.stlouisfed.org/files/docs/publications/cfc/cfc_19011214.pdf) p. 28, [1903-07-25](https://fraser.stlouisfed.org/files/docs/publications/cfc/cfc_19030725.pdf) p. 26, [1904-09-03](https://fraser.stlouisfed.org/files/docs/publications/cfc/cfc_19040903.pdf) p. 25, [1905-12-23](https://fraser.stlouisfed.org/files/docs/publications/cfc/cfc_19051223.pdf) p. 35 and [1906-01-13](https://fraser.stlouisfed.org/files/docs/publications/cfc/cfc_19060113.pdf) p. 31.
- The final trial used the Social Security Bulletin for [June 1959](https://www.ssa.gov/policy/docs/ssb/v22n6/v22n6p22.pdf) pp. 5 and 6 and [February 1960](https://www.ssa.gov/policy/docs/ssb/v23n2/v23n2p23.pdf) p. 8.

## Isolating a failure in batch OCR

The four Canadian scans yielded 1,004 attempted crops. The 26-pixel grayscale view returned text twice. The 32-pixel binary view returned text 991 times. The two observations never agreed on nonempty text. I treated these pages as exposed for a separate diagnostic experiment.

I reconstructed the 64-cell batches in their original order, with each pair of views stacked in 48-pixel slots. I repeated the English Tesseract invocation with page segmentation mode 6. The control reproduced every reading. With the original binary text held fixed for comparison, I reran the grayscale images twice.

- Painting the binary slots white left the grayscale pixels and positions unchanged. Grayscale text appeared in 639 slots and agreed with the original binary read 45 times.
- Packing those grayscale slots together gave 702 nonempty reads and 49 agreements.

Both variants yielded three changed agreements inside the marked regions. Two were correct and one was wrong. One page still produced zero grayscale reads in both conditions. The neighboring crops materially affected OCR. Extra reads require their own checks. These trials do not change the shipped crop batching, proposals or preview scores. A useful next experiment would vary the composition of the batch on new pages while holding crop pixels and the OCR settings constant.

## Blinded crop audit after scoring

I shuffled the 149 preview candidates with 11 held crops and supplied the original pixels, neighboring margins and boundary ticks to two independent transcription agents. Each agent saw half the crops, without any OCR output, expected strings or eligibility flags. I compared the locked transcriptions after removing whitespace. All 25 previously marked readings matched. Of the 124 candidates outside the original regions, 123 matched and one was uncertain. Of those 124 extra candidates, 106 came from development pages. This is a selected-crop check of the visible characters. Field ownership, missed values and general accuracy require separate tests.

I repeated this check for all 367 held entries with full character support, shuffled with 17 preview crops. Three additional independent readers transcribed separate subsets. All 62 previously marked held entries matched. Among 305 outside the original sample, 298 matched, five remained uncertain and two disagreed. One dispute involved a damaged round digit. The other was a raised footnote that both OCR reads had prefixed to an amount as a leading digit. The original conflict kept both readings on hold. A reviewer should compare character baselines and inspect superscripts even with complete support.

## Cost and verification

A separate optimized Rust driver ran the same character check over decoded pages, original words and saved crop readings. The median incremental time in a single pass was 2.0 ms across all 57 pages and 5.7 ms across the 44 pages with located cells. The slowest page took 55.5 ms under shared load. These timings exclude PNG decoding, grid search, OCR and serialization.

The compiled example and the separate driver produced equal evidence arrays on all 57 pages. The original JSON fields matched the earlier reader on every page, including the 17,641 cell records and 912 proposals. The final focused Rust run passed 42 tests. Under heavy shared load, an earlier compilation was killed and one Tesseract call timed out. Both operations succeeded on retry with the same limits.

The scorer rejected 4,043 mutations to development evidence, including missing characters, duplicated rows, out-of-range pointers, invalid rectangles, changed proposals and held entries carrying text. I separately removed the hold from each fully supported blocked entry across the 57 pages and tried to substitute its reread. The auditor rejected all 367 attempts, including 248 original conflicts and 119 column conflicts. These checks exercise specific failure modes. Use a fresh reader replay to check the entire evidence array.

## Handoff for Studio

Root's `feat/cell-trace` at `7fff804` identifies a Studio cell by revision, page, block and saved row and column. This reader indexes a separate array of physical cells on one source image. Keep those address spaces separate. Any future attachment should check the image digest, map coordinates, require a unique match to the exact saved cell and preserve edits and warnings. Repeated amounts make a text lookup unsafe. No Studio integration or change to the ordinary parser is included here.
