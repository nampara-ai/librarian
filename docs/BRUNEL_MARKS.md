# Brunel | When a printed mark changes the amount

The ruled scan experiment now checks the original pixels before either path offers text. On real scans a raised reference became a hundreds digit, and both crop views dropped a clearly printed leading decimal. Both proposals are now withheld. Reviewers still have the source image, original words, crop readings and coordinates. **Every surviving suggestion requires inspection.** There is no change to parse output, Studio, storage or automatic correction.

## What changed

The opt-in [ruled reader](../crates/librarian-native/src/ocr/ruled.rs) keeps its existing grid, ownership, crop bounds and budget of 256 cells per page. The [mark check](../crates/librarian-native/src/ocr/ruled/marks.rs) finds eight-connected components in bounded source windows. It can emit one reason per cell, in this order.

- `raised_digit` means neighboring substantial components have displaced bottoms. The check allows some drift with horizontal distance and accepts smaller type on the baseline. A fragment, ordinary letter or touching glyph can mislead it.
- `faint_mark` identifies a detached dot near the baseline or a horizontal stroke near mid-height present at a threshold of 211 with fewer than two pixels below 155. The inspection includes both margins inside the owned cell and the gaps between digits. The transcriber receives the original tight crop.
- `unaccounted_mark` means an all-digit original or an all-digit agreement leaves detached dark punctuation unexplained. A vertical break on each interior side separates the mark from a damaged stroke. This reason can depend on the readings. A warning never supplies a sign or decimal point.

Warned cells supply neither a proposal nor a character match. They cannot teach digits or count toward the three supporting rows for a missing amount. Contradictory column evidence retains its veto. The reader collects all warnings before it checks proposals. This matters across 64-cell batch boundaries. Warning counts include cells outside the OCR queue, prose and untouched originals. Treat them as reasons to abstain, with no implied classification of the printed symbol. Connected marks, faint strokes over 210, isolated single pixels and marks outside the owned area can escape the check.

## Controlled reproductions

English Tesseract 5.5.0, one OpenMP thread, Python 3.12.16 and Pillow 13.0.0. The supplied strip experiment reproduced 56 joined readings in 64 raised-reference fields, including 53 with both boxes covering the text and both confidences at least 0.65. The synthetic page generator here drives the compiled example through grid discovery, selection, image-rs Triangle resizing, OCR, proposals and the page-specific digit check. It supplies 32 other cells for anchors and printed examples. These panels concentrate one defect and cannot estimate its frequency.

The unguarded comparison is `94da7cd`. The first reading varies in slot 40 while the pixels stay fixed. The smaller leading 6 ends 12 pixels above the other digits in the raised case. The two aligned controls end at the common baseline. The raised slot reads 612 twice with coverage and confidences 0.552 and 0.821 in Rust. Pillow bilinear gave 0.593 and 0.821. The weaker view prevents an ordinary proposal there.

| Original in slot 40 | Raised 6 beside 12, unguarded | Raised, guarded | Ordinary or small aligned 612, both readers |
| --- | --- | --- | --- |
| Missing | Digit match offers 612 | Warning | Ordinary proposal 612 |
| 12 at 0.41 | Digit match offers 612 | Warning | Ordinary proposal 612 |
| 12 at 0.95 | Digit evidence held on confidence | Warning | Ordinary proposal 612 |
| Separate 6 and 12 | Concatenation already equals 612 | Warning, both words retained | Already equal |

With slot 40 missing, 55 ordinary proposals got through on the raised page, including 53 exact fusions. Three additional digit matches offered fused strings. All 64 raised positions now carry warnings. The aligned controls above refer to the target alone. Their 63 neighbors are raised. With ordinary neighbors around the raised target, the views read 512 and 612 and neither path offered the target, under all four priors.

For leading dots and minus signs, gray 154 retained the mark and the unguarded views disagreed at the target. At 155, 185 and 210, all 64 proposals per panel lost the mark. Looking inside the number mattered too. A margin check missed 64 internal dots at 185. Even at 154, with the dot inside the dark mask, 63 bare proposals passed before the dark mark check. The one-pixel dust and vertical line panels test specificity. At 154, either can already disrupt the original reading. At the three lighter shades, both controls kept all 64 ordinary proposals per panel.

## What changes when a neighbor changes

I kept the target's two 384 by 48 slots byte-identical and swapped its position with slots 0, 18 and 63. In the raised neighborhood all four positions read 612 twice. With ordinary neighbors the first view read 512 in three positions and 612 in position 18. The second view always read 612.

1. With `-c tessedit_write_images=1`, Tesseract's two processed first views differed by one pixel in slot 40. The ink counts were 280 and 279. Both second views contained 424 black pixels.
2. I copied each processed target mask back into both neighborhoods as pure black and white, then verified the resulting processed target pixels. Each fixed mask read 612 with raised neighbors and 512 with ordinary neighbors in the first view. This locates a second dependence after binarization. It leaves the precise segmentation or recognition mechanism open.
3. I split the same sheet into 128 TIFF pages, preserving pixels and order. Both contexts gave 512 and 612 with either page segmentation mode 6 or 7. Isolation stabilized a disagreement. In all three arrangements the source mark still requires inspection.

The faint Liberation Serif sheet at gray 144 produced zero grayscale readings. Removing the binary neighbors left 64 exact grayscale readings, of which five matched the old binary reads. Autocontrast produced 61 exact grayscale readings and changed the unchanged binary slots' exact count from five to three. At gray 151 the original grayscale view produced 64 nonempty readings with zero exact. DejaVu Sans Bold at 145 reached 64 exact pairs with autocontrast. A recovered string alone is weak evidence.

The default mixed sheet uses a 26-pixel grayscale view and a 32-pixel view thresholded below 155. The optional local mode thresholds each resized crop separately, using Otsu’s method on the smaller view and the midpoint of the 10th and 90th percentiles clamped to 155 through 210 on the larger one. The isolation trial packs those local views into a multipage TIFF and runs one Tesseract process per batch with mode 7. Each page number fixes a slot even if it has no words. This changes packing and segmentation together in the field trial. All three modes use the same eligibility and review rules.

## Sampling and measures

Independent readers transcribed contiguous regions from public scans with the parser output hidden. Inputs were checked against 96 earlier image digests and each other. No project benchmark inputs, answer keys or training sets were used. The keys, layouts and source crops stay private. Counts are descriptive for these selected regions. Pages from one volume share typography and damage. The experiment has no population error bound.

| First use | One-based PDF pages | Fields |
| --- | --- | ---: |
| [Federal Home Loan Bank Review, September 1941](https://fraser.stlouisfed.org/files/docs/publications/fhlbr/fhlbr_194109.pdf) | 29 to 34 at 280 dpi | 605 |
| US Statistical Abstract, 1950 | [Chapter 4](https://www2.census.gov/library/publications/1950/compendia/statab/71ed/1950-04.pdf) pp. 8, 31, 50, 64 and [chapter 6](https://www2.census.gov/library/publications/1950/compendia/statab/71ed/1950-06.pdf) pp. 8, 12 | 547 |
| [Statistics of Steam Railways, 1935](https://publications.gc.ca/collections/collection_2016/statcan/52-D-22/CS52-D-22-1935-eng.pdf) | 5 to 8 and 12 at 300 dpi | 241 |
| [Monthly Bulletin of Agricultural Statistics, 1940](https://publications.gc.ca/collections/collection_2017/statcan/21-003/CS21-003-33-380-eng.pdf) | 6, 8, 9 at 300 dpi | 194 |
| [Retail Trade, 1939](https://www2.census.gov/prod2/decennial/documents/04050430v1p1ch1.pdf) | 5, 9, 10, 12 at 300 dpi, 2 by 2 averaging on the last three | 384 |
| [Abstract of the Fifteenth Census, 1930](https://www2.census.gov/prod2/decennial/documents/00476589ch02.pdf) | 11, 12, 13, 15 at 300 dpi | 409 |

A field must match a unique grid cell. Unlocated fields earn zero exact credit and stay in the field denominator. Exact counts cover nonblank references after removing whitespace. Adjacent superscripts are recorded independently of the amount. Standalone parenthesized references retain their punctuation. A printed decimal midpoint in the agricultural bulletin is keyed as a period. A useful candidate changes the original to the exact answer. Wrong counts include false fills. Damage counts changes to correct nonblank originals. Omissions count empty previews on located nonblank fields. A pair is a nonempty agreement before the proposal checks. Decimal errors compare literal period positions in digits from the right. Sign errors compare literal signs and parentheses against the key. These last two counts concern offered text. The score makes no currency or locale inference.

## First trial on 20 pages

The first reader had the baseline and faint margin checks. The same 1,587 fields included 115 blanks. Grid discovery located 1,044 fields, leaving 543 unlocated, including all 194 in the agricultural bulletin. The original words were exact in 465. There were 580 marked attempts and 2,175 attempts across the full pages. Each arm made 41 OCR calls, excluding language inventory. Wall seconds include PNG handling, OCR and serialization, plus Python packing for TIFF. These single runs used unoptimized builds under variable shared load. They exclude the common first parse. An extra scratch thumbnail path failed before processing and was excluded. All 20 source pages completed in every arm.

| Arm | Exact first / second view | Empty first / second | Pairs right / wrong | Useful / wrong offers | Damage | Decimal errors | Omissions | Exact preview | Seconds |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Earlier mixed | 351 / 342 | 9 / 1 | 297 / 71 | 22 / 8 | 2 | 2 | 133 | 485 | 262.1 |
| Guarded mixed | 351 / 342 | 9 / 1 | 297 / 71 | 20 / 7 | 2 | 2 | 134 | 483 | 259.2 |
| Local | 340 / 354 | 1 / 2 | 286 / 65 | 16 / 5 | 2 | 1 | 136 | 479 | 225.1 |
| Isolated local | 354 / 351 | 1 / 2 | 291 / 62 | 20 / 2 | 0 | 1 | 136 | 485 | 354.4 |

No marked false fills or sign errors occurred. The two 20s share 15 useful fields. Each method found five the other missed. Isolation removed all seven wrong guarded mixed offers and introduced two others. The mixed preview changed two correct originals, one in the hundreds place and the other in two digit positions. Both are still failure cases. A second blinded reading of 12 selected crops confirmed the raised reference and these two losses. One worn amount differed in the units digit between readers. Both readings disagreed with the proposed value. The frozen key stands.

Of 32 adjacent raised references, 27 were located and 22 warned. Of 163 small aligned examples, 143 were located and two warned. The warning withdrew a fused reference and two correct amounts. These samples underrepresent touching and severely skewed type. A legitimate small leading digit can still be rejected.

## Second trial on four retail pages

The next version added faint interior checks and denied positive column votes to warned cells. Of 384 fields, 380 were nonblank. This set included 169 decimal amounts, 46 leading decimals, 24 explicit signs, four blanks and 13 standalone references. One damaged field was uncertain. The grid located 204 fields, with 52 exact originals and 152 marked attempts. Across the pages each arm attempted 262 cells in five calls.

| Arm | Exact views | Empty views | Pairs right / wrong | Useful / wrong offers | Omissions | Exact preview | Seconds |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Earlier mixed | 109 / 113 | 1 / 1 | 99 / 19 | 12 / 2 | 9 | 64 | 33.0 |
| Guarded mixed | 109 / 113 | 1 / 1 | 99 / 19 | 11 / 2 | 10 | 63 | 31.6 |
| Local | 96 / 115 | 1 / 1 | 90 / 21 | 11 / 2 | 10 | 63 | 30.6 |
| Isolated local | 102 / 112 | 0 / 0 | 96 / 18 | 11 / 2 | 10 | 63 | 49.4 |

Each arm made two decimal errors and zero false fills, sign errors or changes to correct originals. Each error dropped a leading dot and inflated the amount tenfold. The guard withdrew a correct three-digit amount. The first trial's reduction in wrong offers with isolation failed to repeat here. I kept the mixed sheet as the default and added the dark mark check after this trial.

## Third trial on four population pages

The reader now checked for detached dark marks that digit-only strings omit. This sample had 409 fields, 394 nonblank, 250 internal decimals and 13 raised references. The grid located 260 fields including five raised references, of which three were warned. Of 67 short bare integers, 18 were located and one warned. The original was exact in 129 fields. Two unclear decimal points inferred from their columns stayed flagged. One was unlocated and the other received no candidate. There were 136 marked attempts and 542 total attempts in 11 calls per arm.

| Arm | Exact views | Empty views | Pairs right / wrong | Useful / wrong offers | Omissions | Exact preview | Seconds |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Earlier mixed | 48 / 47 | 3 / 2 | 37 / 36 | 7 / 0 | 3 | 136 | 45.4 |
| Guarded mixed | 48 / 47 | 3 / 2 | 37 / 36 | 6 / 0 | 3 | 135 | 42.8 |
| Local | 45 / 46 | 3 / 2 | 31 / 28 | 5 / 1 | 4 | 133 | 35.6 |
| Isolated local | 43 / 46 | 3 / 2 | 27 / 23 | 5 / 0 | 4 | 134 | 55.1 |

The baseline check cost a correct two-digit amount. Local changed the units digit of a correct decimal. All other arms left correct readings intact. The four arms recorded zero false fills, sign changes against the key and decimal scale errors. These pages give little evidence about leading decimals.

A subsequent code review found a gap between component filters. A light dot with one dark core pixel lost that pixel as dust in the first pass. The second pass treated the same pixel as evidence that the whole dot had already been seen. A control with a 154 core in a 185 dot produced 63 wrong bare offers. The light pass now requires at least two dark pixels before deferring to the dark pass. The compiled reader withheld all 64 fields in the mixed-shade panel. Across 37 synthetic panels the final reader offered no bare amount for the raised, leading dot, internal dot, minus or mixed-shade challenge fields. The ordinary and small aligned target controls kept their original behavior.

## Replays with the final checks

I replayed the original cells, source images and both saved crop readings through the Rust warning, proposal and digit code. I compared the resulting JSON against direct runs of the compiled example for two pages under both threshold modes and a tagged TIFF run. The replay preserves OCR output. It measures the changed decision rules. A separate optimized driver took a median 47.5 ms, maximum 272.6 ms for those checks over 57 historical pages under shared load, excluding decoding, grid detection, OCR and serialization.

- **First 28 pages combined.** The 2,380 fields included 2,246 nonblank. Of 1,508 located fields, 868 were reread. Across full pages there were 2,979 rereads in 57 calls per arm. The original words scored 646 exact. The final mixed check stopped one fused footnote, one missing internal decimal and two missing leading decimals. It also withdrew four correct offers. Among located fields it warned on 25 of 32 raised references and three of 143 small aligned digits. The last mixed-shade change added one warning among the small digits. It changed no offers in the 28 pages.
- **Earlier [digit experiment](BRUNEL_DIGITS.md).** On 57 pages including eight controls, a complete preview fell from 996 to 992 exact over 3,090 nonblank fields. Three labeled proposals and one labeled digit match were correct withdrawals. No labeled errors were removed. Across the entire pages 36 proposals and six digit matches disappeared, nine proposals through lost column support. All 24 remaining labeled digit matches were correct. The previously held decimal with a raised numeric reference now triggers a warning. No digit matches were added. The broad check flagged 3,264 possible raised components, 399 faint marks and 41 unexplained marks in 17,641 cells. These counts include text and broken print. A warning is too noisy to serve as a footnote label.
- **Canadian business statistics, four pages within those 57.** With 1,004 whole-page attempts and 16 calls per arm, 121 attempts touched the marked sample. The original views produced 0 and 5 exact strings on those 121 and zero nonempty pairs. Local produced 19 and 21 exact, with 15 right and 50 wrong pairs. Isolated local produced 22 and 22 exact, with 17 right and 43 wrong pairs. No arm supplied a candidate on a marked field. The 71 exact originals stayed intact. Two local and three isolated offers elsewhere lack labels. Guarded mixed, local and isolated local took 89.0, 99.4 and 98.5 seconds respectively.

| Replay on 28 pages | Useful / wrong offers | Damaged originals | Decimal errors | Remaining omissions | Exact preview |
| --- | ---: | ---: | ---: | ---: | ---: |
| Earlier mixed | 41 / 10 | 2 | 4 | 145 | 685 |
| Guarded mixed | 37 / 6 | 2 | 1 | 150 | 681 |
| Local | 32 / 5 | 3 | 0 | 153 | 675 |
| Isolated local | 36 / 2 | 0 | 1 | 152 | 682 |

The mixed reader's seven labeled digit matches were all correct. The six wrong offers came from the ordinary path. There were zero labeled false fills or sign errors. In particular, a high confidence reading can still change a correct amount. The ordinary path can offer a longer digit sequence even when the original confidence is high. The aligned 612 control above demonstrates that behavior.

## Checking whether an offer survives a change of packing

After seeing the three trials, I added an exploratory intersection to the scorer. It uses the mixed reader as the source of possible offers. Keep an offer for this count only if isolated local also offers exactly the same text at the same cell. The second path must pass its own eligibility and evidence checks. A raw agreement or held match supplies no vote. The engine and pixels are shared. The errors can be correlated.

On replay the intersection retained 29 useful and zero wrong labeled offers. It withheld eight useful and six wrong offers. Across full pages it retained 119 of 160 offers. The remaining 90 shared offers fell outside the prespecified regions. Checking every batch on pages with at least one mixed offer would add 38 calls across 14 pages. I ran complete arms for measurement. This estimate assumes the original packing for each rechecked page.

### First use of the intersection on a fresh volume

I froze the intersection before scoring three 150 dpi pages in the [1900 Census Abstract, part 4](https://www2.census.gov/library/publications/decennial/1900/abstract/1900-census-1902-abstract-part-4.pdf), PDF pp. 19, 21 and 25. The sample covers 12 consecutive state or territory rows on each page, 204 integers including 155 with grouping commas. The grid located 168, 115 were exact and 32 were empty. The marked regions received 69 of 348 rereads in seven OCR calls per arm.

| Arm | Exact views | Empty views | Pairs right / wrong | Changed pairs right / wrong | Seconds |
| --- | ---: | ---: | ---: | ---: | ---: |
| Earlier mixed | 56 / 56 | 1 / 0 | 49 / 0 | 33 / 0 | 23.1 |
| Guarded mixed | 56 / 56 | 1 / 0 | 49 / 0 | 33 / 0 | 22.8 |
| Local | 54 / 53 | 0 / 0 | 49 / 3 | 32 / 3 | 22.0 |
| Isolated local | 52 / 54 | 1 / 1 | 45 / 3 | 30 / 3 | 27.4 |

None of the arms offered text within those regions. All preview counts remained at 115. This trial supplied no estimate of the intersection's precision. Five mixed offers appeared elsewhere on these pages, three also offered under isolation. All three pages would require rechecking. The mixed reader withheld 33 correct changed agreements in the marked regions.

### Blind audit of every mixed offer

I shuffled all 165 mixed offers from the 31 pages. Three readers each received 55 numbered source crops, with no OCR strings or arm identities. I included the 43 already labeled candidates as a check. Thirty-seven readings agreed with their key, four were uncertain and two differed. Both differences were on worn amounts already counted as wrong proposals. The new readings also disagreed with the proposals. I retained the original keys.

The first 28 pages supplied 90 shared offers outside the labeled regions. Independent readings matched 84, disputed three and left three uncertain. For the 27 additional mixed offers outside those regions that isolation failed to support, 20 matched, five differed and two remained uncertain. On the three new pages, four of the five offers matched, including all three shared offers. One unshared offer differed.

Two further readers each saw a shuffled set of 32 wider crops with neighboring rows. These included every disputed or uncertain crop, all five new offers and eight additional examples. **Both readers agreed with all three disputes among the 90 shared offers.** Twice both modes apparently read a final 3 as 8. The third involved a leading 5 read as 6. The wider reads resolved all three uncertain shared offers in favor of the OCR. Both readers agreed with all five new offers. These are selected-crop observations. They cannot measure table recall or establish that the digit belongs to the right row. The three disputed amounts are a practical reason to keep the intersection out of automatic correction.

For the 33 correct changed pairs in the newest fixed regions, the first ordinary block was coverage in 13, column support in nine, a baseline warning in eight, original shape in two and confidence in one. Investigate coverage and damaged strokes on fresh pages. Any relaxation also needs matched negative cases.

## Reproduction and audit

Build the example in this checkout. Use an upright opaque PNG, the same first-pass layout and the same language in every arm. The earlier reader for comparison is the example built at `94da7cd`. Keep its output in a separate directory. The first three trial versions are successive development snapshots. The commands below reproduce the final decision procedure and controls. Hand-transcribed regions, source image hashes, raw outputs and interim executables remain local.

```sh
cargo build --release --locked -p librarian-native --example ruled_review
reader=target/release/examples/ruled_review
mkdir layouts mixed local isolated
librarian parse page.png --ocr --words --pdfium "$PDFIUM" -o layouts
"$reader" page.png layouts/page.layout.json eng > mixed/page.json
"$reader" page.png layouts/page.layout.json eng --local-thresholds > local/page.json
python3 tools/bench/ruled_isolation.py "$reader" page.png layouts/page.layout.json eng > isolated/page.json
python3 tools/bench/ruled_views.py KEY IMAGES layouts mixed local --isolated isolated
python3 tools/bench/ruled_digits.py KEY IMAGES layouts PREVIOUS mixed
python3 tools/bench/ruled_mark_controls.py "$reader" NEW_DIRECTORY > controls.jsonl
python3 -m unittest discover -s tools/bench -p test_ruled_digits.py
```

For these commands put page.png under IMAGES or use the current directory for IMAGES. Follow the [pixel review](BRUNEL_PIXELS.md) for PDFium and the private key format. The optional `roles` list gives one category per field. Python needs Pillow and blake3. The controls use DejaVu Sans or a supplied `--font` path. Font versions, image scaling and OCR versions matter. The POSIX isolation helper needs a TIFF-capable Tesseract. It creates a temporary adapter for the example's child processes, checks every page and its word bounds, and tags the output. The Rust reader has no new dependency.

The scorer checks the final preview directly against each key and independently reconciles nonblank gains, losses and restorations. A blank filled with 7 produces one false fill, one regression and zero lost nonblank exact fields. A missing original with printed -7 or (7) proposed as 7 now registers a lost sign. `signed_changes` still compares the original with a digit candidate. `preview_sign_losses` covers both proposal paths against the key. `pages_with_gain` compares against the previous complete preview. `pages_above_original` uses the earlier ordinary proposals as its baseline. The audit checks original identity and ownership, holds, source rows, surviving column support and blocked cells beyond the labeled regions.

Keep both alternative modes experimental. The next decisive evidence would come from separate institutions and print processes, with substantial numbers of leading decimals, real superscripts, signed credits and erased strokes. Measure the intersection on unchanged inputs before choosing an operating rule. Count changes to correct originals and the cost per useful retained candidate. A separate geometry investigation is warranted wherever the grid fails to reach the amounts in the first place.
