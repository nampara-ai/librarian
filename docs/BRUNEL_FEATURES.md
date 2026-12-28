# Printed digit features learned on one page

A 7 by 7 grid of grayscale sums and a 57-component transform give two ways to compare a damaged digit with nearby print. The useful test was whether both find the same digit in other rows. Keep the result advisory. Both methods share cuts, labels and often the very same examples.

**The final six-page trial caught three of five wrong keyed proposals.** Across those full pages the test drew six flags. Two independent visual readers confirmed four OCR errors and two false alarms. The rule leaves all six proposals and their evidence intact. The two false alarms would be harmful if this were a correction rule.

## Reproducing the supplied probe

I ran the supplied Python probe on five DejaVu faces and twelve Liberation faces, one rendering per digit and face. The two small fixed classifiers scored 34 and 38 out of 50 on DejaVu, then 71 and 78 out of 120 on Liberation. Both called a blank zero. The first called eleven of twelve clean Liberation sixes eights and one zero. Both recognized all twelve eights.

The supplied pure Python expansion agreed with the first classifier on 650 presentations of 170 glyphs and on the blank. Its 47,040 expanded floats and lists occupied about 1.55 MB by recursive object sizing. Setup cost 3.27 CPU seconds in CPython 3.12.16. Median warm time per centered glyph was 8.46 ms for that code and 0.66 ms for the first NumPy version with precomputed weights. The shared host gave noisy timings. In a short check for the reported leak in the second expression, resident memory increased by 28 KiB between calls 500 and 5,500 with the powers recomputed. A separate run with fixed weights showed no growth from call 1,000 to 5,500. These measurements cover one build of NumPy 2.3.5.

The DejaVu nearest-neighbor experiment used generated labels. All five Liberation conditions reused the same underlying glyphs.

| Representation | Centered | Right one pixel | Down one pixel | Blur | Threshold |
| --- | ---: | ---: | ---: | ---: | ---: |
| Pixels | 114 | 101 | 91 | 114 | 115 |
| Transform | 120 | 120 | 120 | 120 | 119 |

## Measurement

Use [the window study](BRUNEL_TOUCHING.md) to obtain original training boxes, target windows and baseline votes. Rebuild the bank for every page. No test key, review proposal or prior page supplies a label. A first-pass word can have a wrong label even at high confidence. The row exclusion applies to matching and width calibration.

- Center a dark-on-light grayscale crop as positive ink on a 28 by 28 canvas, at height 20 with proportional width. Reject out-of-bounds, tiny, very wide, flat and nearly empty windows. Reject short marks as query digits. Preserve the printed amount, its zeroes and its punctuation.
- The supplied nested gradients produce six fields, including two copies of the horizontal minus vertical derivative. Multiply by ink. An inverse real transform would yield 3 by 2 by 28 by 54 values. Compute the requested coefficients by contracting four horizontal and three vertical basis rows and the six channels. Double interior horizontal frequencies. Keep the first 57 values in the supplied transposed order. Take derivatives within each tile.
- On 128 normalized scan crops the largest absolute difference from individual NumPy inverse transforms was below 6e-18. Median CPU times for nine warm batches of 128 were 54.0 ms for individual transforms, 49.3 ms for one batched transform and 19.3 ms for the partial projection. One BLAS thread. These numbers exclude matching and OCR.
- Compare cosine similarity on identical eligible crops for pixels, 49 pooled values, the 57 values, a signed-byte round trip of that vector, and the mean of pixel and transform scores. The last score is called `hybrid`. A 57-byte vector needs separate provenance and matching code. The Python experiment expands its codes to floating point. It measures quantization error.
- Require eight represented digit classes after shape filtering. A forced nearest neighbor is a diagnostic. A `_two` vote needs a second example of the same label from a distinct row ahead of every rival. Ties with the runner-up abstain. The native matcher has its own shape gates and thresholds. Its coverage differs.
- `consensus` requires two votes from native, pooled and transform readings and vetoes any dissent. Each pairwise comparison requires both named voters. A flag requires an equal-length proposal with a different digit at a supported position. A flag on a wrong amount is a detection. It need not explain every error in that amount.

## Real scans and selection order

The [first 31 pages](BRUNEL_TOUCHING.md) consist of 12 earlier pages, 12 further pages from four volumes and seven pages reserved before measuring the three-method rule. The first 24 informed feature selection. I froze that rule before scoring the seven. I compared the three pairs after reviewing those results. The pair results on all 31 are exploratory.

| Keyed digit comparison | Earlier 12 | Further 12 | Reserved seven | Final six |
| --- | ---: | ---: | ---: | ---: |
| Pixels | 978 / 1,006 | 747 / 822 | 208 / 215 | 574 / 605 |
| Pooled | 984 / 1,006 | 732 / 822 | 203 / 215 | 577 / 605 |
| Transform | 975 / 1,006 | 751 / 822 | 210 / 215 | 586 / 605 |
| Quantized transform | 975 / 1,006 | 751 / 822 | 210 / 215 | 587 / 605 |
| Mean score | 985 / 1,006 | 750 / 822 | 209 / 215 | 582 / 605 |
| Native votes | 844 / 846 | 527 / 531 | 235 / 236 | 491 / 500 |
| Three-method votes | 892 / 892 | 631 / 637 | 189 / 192 | 540 / 541 |
| Pooled and transform votes | 858 / 858 | 609 / 611 | 188 / 190 | 532 / 532 |

Each denominator counts votes on equal-length keyed references. The first five rows use forced choices. The others can abstain. Among 646 matched fields on the first 31 pages, 97 had a different window count from the reference. Those fields contained 343 unaligned forced transform votes. Another 12 forced votes fell on non-digits. The original transform and its byte version differed on nine of 2,043 directly comparable positions. Equal aggregate scores conceal changed readings. On the 1935 subset, pixels scored 480/499, the transform 472/499 and the mean 484/499.

The paired method voted correctly on 120 sixes and 150 eights in the first 31 pages. It still challenged a correct six outside the key. The first 12 included 35 keyed proposals on the 1935 pages. The paired method challenged all three known 8-to-6 errors, none of the other 32, and five additional proposals outside the keys. Both blind readers confirmed four of those five as wrong.

| Whole-page review | Ordinary proposals | Three-method flags, errors / false alarms | Paired flags, errors / false alarms | Paired proposals with any vote |
| --- | ---: | ---: | ---: | ---: |
| Earlier 12 | 609 | 7 / 1 | 7 / 1 | 182 |
| Further 12 | 474 | 6 / 3 | 6 / 0 | 153 |
| Reserved seven | 447 | 1 / 2 | 1 / 1 | 43 |
| Final six | 493 | 4 / 8 | 4 / 2 | 183 |

Two independent visual transcriptions covered the union of the methods' flags and comparison cells, shuffled and stripped of OCR readings. They are selected checks. The whole-page table measures flag outcomes. It cannot measure total error prevalence. For the 31-page replay, 289 keyed proposals contained ten disagreements. The pair caught six, missed four and challenged zero correct keyed proposals. Two of its ten flags outside the keys were false alarms. One apparent miss on the reserved seven is disputed. Four subsequent blind readings agreed with the OCR digit 8 where the fixed key had 6. I kept the original score.

## Fresh check of the selected pair

I fixed the pair on the previous data, then scored two additional public volumes. I verified the flags against a separate frozen implementation of the decision. I kept all 27 uncertain references, as well as the negative controls. Checksums excluded repeat PNGs across the 25 newly sourced pages and the earlier 139.

- [1938 vital statistics](https://www.cdc.gov/nchs/data/vsus/VSUS_1938_1.pdf), PDF pages 170, 200 and 230 at 200 dpi. The 256 consecutive keyed cells contain 249 numbers and seven dashes. Column rules and row spacing define the cells.
- [1937 Comptroller report](https://fraser.stlouisfed.org/files/docs/publications/comp/1930s/compcurr_1937.pdf), pages 743, 732 and 769 at 200 dpi. The 237 cells include 233 numbers and four dash runs. The sample covers ruled subtotals and rows separated by whitespace.

The grid located 467 of 493 keyed cells. The default reader proposed 82 amounts within the key, including five incorrect amounts. Two blind readers checked all five. The pair caught three and challenged zero correct proposals in the key. One missed error lacked a usable pair. A second missed error had three touching digits and no agreement at the wrong position. Across the full pages, only 186 of 493 proposals had the right number of windows for comparison. Of these, 183 received a paired vote. The 493 full-page proposals and 493 reference fields are different populations.

Of 182 keyed window pairs, 22 had a length mismatch. The remaining 626 digit positions produced 532 paired votes and 94 abstentions. The supported positions included 45 sixes and 47 eights. The 532 correct votes apply to this subset. The raw window matcher made nine digit errors. Supplementing cuts added 17 exact full strings and zero wrong full strings, with two wrong additional digit votes and 37 additional votes at unmatched lengths.

A blind panel of 48 crops included all 38 flags across methods plus ten controls. Readers agreed on all 48. They found eight wrong amounts. The selected pair caught four and also challenged two correct amounts. Both false alarms came from three touching digits outside the keyed regions. The Rust touching check caught three and challenged seven correct amounts on the same panel. Applying either test as a veto would suppress correct readings. Actual suppressions and changes to amounts were zero. Both optional Rust modes retained the default JSON and 21 OCR calls for the six pages.

## Inspecting an alert

Follow the window study commands first. Use Python with NumPy, Pillow and blake3. The new code adds no Rust dependency or model download. The comparison script runs separately. With one BLAS thread a run of all feature methods took 17.2 seconds across the first 31 pages and 5.4 seconds across the final six. These wall times include the in-memory page comparison, exclude validation and scoring, and omit the optional cut perturbations.

```sh
OPENBLAS_NUM_THREADS=1 python3 tools/bench/ruled_features.py private-key.json images layouts control study
OPENBLAS_NUM_THREADS=1 python3 tools/bench/ruled_features.py private-key.json images layouts control study --flags pool_fourier
python3 -m unittest discover -s tools/bench -p 'test_ruled*.py'
```

The default JSON contains counts. With `--flags`, choose `consensus`, `native_pool`, `native_fourier` or `pool_fourier` to include the source digest, cell index and conflicting positions. Keep this index private. The paired pooled and transform option includes each box, the two original cell and character references per method, and a sensitivity check. It shifts each internal edge by one pixel in both directions. It counts how many alternative windows preserve both votes. Zero alternatives means there was no internal edge to test. The flags stay fixed.

I added sensitivity after seeing the errors. Across 22 paired flags, the methods shared at least one original exemplar 21 times. Nine flags shared both exemplars. All four false alarms lost support on at least one nearby cut. Eight real detections also lost support, seven survived every alternative and three had no movable boundary. This is a retrospective observation. Keep the source boxes visible. A new study should test whether independently finding character boundaries improves recall on cells that fail the count check.

## Related engineering

[Philleo-993](https://github.com/jphilleo/mnist-golf-1000) reports 99.25 percent on handwritten MNIST. Its compressed Python payload reuses a factorized filter across four updates, trains with rounded weights and a teacher, and uses PyTorch at inference. I tested compact descriptors and retained an explicit abstention path. I did not run MNIST or import its weights.

[PDFBlood's region reasons](https://github.com/ohernandezdev/pdfblood/blob/a2c10bd89cefd72a1f76be8d86f8106a9f554a8b/src/inspect.blood#L394-L416) and [RAGFlow's OCR routing](https://github.com/infiniflow/ragflow/blob/afd145c138af71ed3d8217355e77b4fcf60c8eab/internal/deepdoc/parser/pdf/parser_ocr.go#L356-L381) are useful precedents for retaining spatial evidence and limiting rereads. RAGFlow's [CTC decoder](https://github.com/infiniflow/ragflow/blob/afd145c138af71ed3d8217355e77b4fcf60c8eab/internal/deepdoc/native/ocr_rec.go#L249-L297) averages retained probabilities. A sequence average cannot establish a particular disputed digit. This work uses the original page crops and separate position-level checks.
