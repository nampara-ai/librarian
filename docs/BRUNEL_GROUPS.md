# Brunel | Reading the digits between printed commas

The optional `--grouped` mode of `ruled_review` checks a narrow case. A cell has visible ink and no assigned words. Two OCR views agree on a comma-grouped integer. The ordinary review has held it. An extra sheet of isolated digit runs can provide evidence for a reviewer. The original words, proposals, warnings, coverage flags and page-local matches stay intact. The parser and exported tables are unchanged.

## Why split a number

The [previous experiment](BRUNEL_MARKS.md) found 33 correct changed agreements held on three Census pages. In 13 cases a crop reading had incomplete coverage. In two of those cases a gap between OCR word boxes measured 14 and 16 pixels in the resized views. Those two gaps contained 58 and 121 pixels darker than 155. Increasing the allowable gap would call visible ink accounted for. A separate check can ask what the ink says.

Another nine agreements lacked column support. The ordinary check requires the same punctuation pattern as the other credible readings. A millions value has one more comma than a thousands value. Both can give evidence about the rightmost separator. The new check compares the *printed positions* of every separator in the target from right to left.

## How to inspect a check

1. Find `cells[check.cell]`. Require two identical whole reads with confidence at least 0.65 each and at least one complete view. The text must begin with one to three digits starting with a nonzero digit and contain one to three comma-separated runs of exactly three digits. Both existing proposal paths must have abstained. A warning or any assigned word blocks the check. A numeric or punctuation word spanning the ink midline also blocks it, even when another cell owns that word.
2. Follow `commas` and `parts[].rect` in source pixels. The boxes use half-open edges. Project the ink below gray 155 onto the horizontal axis before comparing with text. Require isolated, low, tall marks descending below both adjacent digit runs. Reject wide gaps, stray marks and inconsistent widths. Digit runs can contain touching digits. Height and width checks use the crop height and final three-digit run as scales.
3. Inspect `cells[j]` for each index in `peers`. Require three distinct other rows in the same grid column, disjoint vertical spans, original word confidence at least 0.8, clean marks and aligned ink. Height, right edge and each shared comma center must agree within a third of the target height. Larger amounts can supply evidence for shorter ones. Check the rest of the column even after three witnesses. Conflicting formats, including a high-confidence sign next to poorly read digits, veto the check. Alphabetic headings can carry punctuation. A contrary page-local glyph match also vetoes a check when a one-to-one segmentation is available.
4. Compare both `parts[].readings` for every run with the literal digits between the original commas. Require complete coverage, confidence at least 0.65 and exact equality including leading zeros. Only then does the check contain `text`. An absent field preserves the unsuccessful attempt for inspection. One additional Tesseract process handles up to 64 runs, each in two views. A page without eligible runs incurs zero extra OCR calls.

This evidence is correlated. The whole and split reads share an OCR engine, typography and damage. A punctuation rule cannot determine locale. The ink midline test leaves partial overlaps and alphabetic OCR debris unresolved. In two development cases low-confidence alphabetic words overlapped the ink. One development case and one new case had neighboring numeric boxes overlap 38% and 41% of the height respectively. Inspect neighboring rows and the original crop before using an amount.

## Experiment order

All keys were prepared from images without parser output. The twelve new images were checked against one another and 127 previously used image digests. Each key covers selected regions. No benchmark inputs were used. The answers, crops, scan files, digests and raw predictions stay local. Repeated pages in a volume share type and damage.

- **Development.** The [1900 Census Abstract, part 4](https://www2.census.gov/library/publications/decennial/1900/abstract/1900-census-1902-abstract-part-4.pdf), PDF pages 19, 21 and 25 at 150 dpi. These 204 amounts supplied the 33 known holds. A preliminary replay on 88 retired pages, including these three, triggered the split check on one page. The replay used stored whole-cell reads and recomputed page-local matches.
- **First trial.** Member bank call reports for [1927](https://fraser.stlouisfed.org/files/docs/releases/e31/e31_19271231.pdf) page 14, [1941](https://fraser.stlouisfed.org/files/docs/releases/e31/e31_19410630.pdf) page 17 and [1956](https://fraser.stlouisfed.org/files/docs/releases/e31/e31_19560630.pdf) page 14. Federal Reserve annual reports for [1919](https://fraser.stlouisfed.org/files/docs/publications/arfr/1910s/arfr_1919.pdf) page 135 and [1938](https://fraser.stlouisfed.org/files/docs/publications/arfr/1930s/arfr_1938.pdf) pages 52 and 65. Financial scans at 300 dpi. Canadian [manufacturing](https://publications.gc.ca/collections/collection_2016/statcan/31-201/CS31-201-1939-eng.pdf) pages 83 and 89 and [mineral production](https://publications.gc.ca/collections/collection_2018/statcan/26-D-28/CS26-D-28-1931-eng.pdf) page 34 at 240 dpi. These nine pages contain 1,039 amounts and 38 blanks. The prototype offered five readings, all on two call report pages. One was in the marked regions and matched. A separate audit found an unmatched closing parenthesis in a peer row. Requiring compatible punctuation withdrew one correct unmarked reading. A control run on a busy host needed a retry under the same timeout.
- **Second trial.** [United States birth statistics for 1935](https://ftp.cdc.gov/pub/health_statistics/NCHS/publications/DVD/DVD_1/VSUS_1890-1974/1890-1974/1935_birthstat.pdf), PDF pages 86, 89 and 90 at 190 dpi. The reader with the parenthesis and crossing-word vetoes was fixed before evaluating these 240 amounts. It offered nothing. This trial supplies no precision estimate.
- **Later changes.** A low square period and a detached sign next to uncertain digits prompted additional negative controls. A first attempt also vetoed a period in a text heading. The final rule separates alphabetic headings from numeric rows and standalone marks. Treat all results for the final version as replay. The 27 uncertain reference fields stayed in the counts.

## Final replay

| Sample | Fields | Located | Exact with default review | Exact including split readings | New offers inside / outside key |
| --- | ---: | ---: | ---: | ---: | ---: |
| Census development | 204 | 168 | 115 | 120 | 5 / 6 |
| Call reports | 394 | 394 | 140 | 141 | 1 / 3 |
| Federal Reserve annual reports | 416 | 350 | 265 | 265 | 0 / 0 |
| Canadian industry | 267 | 0 | 0 | 0 | 0 / 0 |
| Birth statistics | 240 | 222 | 90 | 90 | 0 / 0 |
| Twelve new pages | 1,317 | 966 | 495 | 496 | 1 / 3 |

**Five of the 33 holds gained a correct review candidate.** Two had incomplete coverage, three lacked ordinary column support and 28 remain. All five came from one page. One other marked check correctly abstained when a split view returned a letter for a digit. On the three development pages the extra pass checked 16 amounts in 32 runs and offered 11, raising the OCR call count from seven to eight.

**One of the 1,279 nonblank fields on the new pages gained a correct candidate.** The grid located 929 nonblank fields and 37 of 38 blanks. The additional check made zero wrong offers inside the key. The numbers come from one active page, the 1956 call report. The other eleven new pages triggered zero extra calls. The full twelve-page trial used 28 original OCR calls plus one for eight digit runs. Every original review matched the pre-change JSON after removing `group_checks` across all 15 pages. The Canadian pages produced zero grids. A reader downstream of that failure has no opportunity to help.

Two separate visual readers transcribed 32 shuffled crops with neighboring rows, covering every original split attempt and 11 comparison cells. Both agreed on all 32 readings. Selected crops provide a check on printed text. They cannot establish table recall or correct row ownership. The original answer keys stayed fixed.

The existing default review suggested three wrong amounts in the 1935 sample. All three read a printed 8 as 6 in both views. One would replace a correct original. Another had confidence above 0.95 in both views. Two further visual readers independently confirmed the three references in a shuffled 16-crop check. As a diagnostic I passed all 609 ordinary proposals on the twelve pages through the existing page-local conflict test. It caught zero of those three mistakes. It flagged seven other amounts outside the keys, all on the same 1935 volume. Two blind readers agreed on a shuffled panel of these seven and nine controls. They disputed four of the seven suggestions and confirmed three. Three of the four disputed suggestions also appear to read an 8 as 6. This is a selected sample. Applying the veto across ordinary proposals would have suppressed three apparently correct suggestions. I left those proposals intact.

I separately traced the existing vertical cuts on the 35 keyed ordinary proposals in the 1935 sample. All three errors and six of the 32 correct proposals reached a joined run whose best cut crossed too much ink. That stops classification for the entire amount. In one wrong suggestion the rejected cut was in the first pair of digits and the error was in the last pair. A separate height limit applied to another correct proposal. These are observations on the same three pages.

The next test should compare each proposed digit against same-page examples even when another character touches its neighbor. Record abstentions by segmentation failure, missing examples and conflicting votes. Freeze the method before collecting new pages and report all digit pairs, correct suggestions suppressed and wrong ones retained.

## Reproduction

Use an opaque upright PNG, the same layout and the same language for both arms. Use `--grouped` alone as the final flag. The optional local threshold comparison is a separate experiment.

```sh
cargo build --release --locked -p librarian-native --example ruled_review
reader=target/release/examples/ruled_review
mkdir -p layouts control grouped
librarian parse images/page.png --ocr --words --pdfium "$PDFIUM" -o layouts
"$reader" images/page.png layouts/page.layout.json eng > control/page.json
"$reader" images/page.png layouts/page.layout.json eng --grouped > grouped/page.json
python3 tools/bench/ruled_groups.py private-key.json images layouts control grouped
python3 -m unittest discover -s tools/bench -p 'test_ruled*.py'
```

Repeat the three page commands for each PNG in a new private [region key](../tools/bench/ruled_review.py). Keep the key separate from OCR. The scorer requires identical baseline JSON after removing the extra checks. It verifies source identity, row ownership, support and candidate geometry from the pixels, checks all split attempts including those outside the key and reconciles the nonblank preview with the reference regions. It does not rerun the glyph classifier. `default_exact` includes prior page-local offers. `preview_exact` also counts the optional readings. Both counts describe what accepting the respective proposals would produce. `all_offers` covers the full pages. `useful`, `wrong` and `false_fills` count only the keyed regions.
