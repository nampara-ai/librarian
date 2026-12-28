# Record transfer checks on annual SEC filings

These checks evaluate signed values and labels in supplied HTML table regions. The two Librarian readers consume identical saved layouts. TableXtract consumes the same serialized HTML regions. Header reconstruction and signed field recovery are in scope. These region-level checks exclude whole-document discovery, images, OCR, unit inference, dollar conversion, treatment of extra predictions and end-to-end error rates.

## Sampling and reference

We used the [SEC submissions data](https://www.sec.gov/search-filings/edgar-application-programming-interfaces) and public [EDGAR archive](https://www.sec.gov/edgar/search/) to identify Form 10-K annual filings by issuer CIK, report end date, accession and primary document. The matching workbook is Financial_Report.xlsx from that accession. A year here refers to the calendar year containing the reported period end.

We selected four convenience samples of fiscal year-end 2024 annual filings. Each group has distinct companies. The first three mix filing service prefixes and include issuers that submit their own reports. The fourth seeks transfer to companies likely to report in thousands. The 18 issuers from the previous review, Boeing and FedEx were excluded. Selection preceded scoring. Each selected issuer had both the annual filing and its SEC Financial_Report.xlsx. All 55 pairs remain in the manifests, including the 18 issuers with zero eligible fields. Parser outcomes played no role in selection. The samples can share templates and publishers. TableXtract's exposure to these issuers in training is unknown.

The separate retro group tests 19 new companies with report dates ending in 2023. We selected the issuers before acquisition and verified all 19 pairs. We intended to reserve 16 other companies for a 2025 check. The first workbook requests returned HTTP 404. We fixed the alternate year at 2022 for that entire issuer list before the detailed diagnosis of the two 2023 disagreements. Across all 16 requests for 2025, all primary documents were available and 15 companion workbook requests returned HTTP 404. We excluded the entire 2025 sample from extraction and scoring. These availability observations describe this retrieval session.

The archive group uses the same 16 reserved CIKs for 2022 and the same USD-million filter. Two required earlier SEC submissions index files. We verified all 16 primary document and workbook pairs. Every 2022 filing had a Workiva marker near the beginning of the source. This checks transfer across years and issuers within a common publishing family. One issuer contributed zero eligible fields. Selection of the 2022 sample stayed independent of the safety change and its scores stayed outside development.

Across all six groups the manifests retain 90 distinct companies. The generator selected 40,978 fields in 1,820 supplied table regions from 71 of them. The remaining 19 contributed zero eligible fields. The samples differ in year, scale and candidate freeze. Report performance separately for each freeze. Keep the initial evaluations separate from subsequent regression runs.

The generator uses the [v2 visible-text rules](../EXTERNAL.md) including symmetric removal of U+200B. The thousand group changes the inline XBRL scale selector from 6 to 3 and the worksheet header check from dollars in millions to dollars in thousands. Every amount stays in its printed unit. With the scale selector set to 6 the three 2024 USD-million groups reproduce the original selector's answer keys and input digests byte for byte. The workbook subset requires agreement on the normalized row name, fiscal end date and displayed signed amount within the matching unit. The workbook and inline XBRL derive from the same filing.

| Group | Eligible issuers / pairs | USD unit | Tables | Fields | Workbook subset |
| --- | ---: | --- | ---: | ---: | ---: |
| fir | 10 / 11 | millions | 248 | 5,394 | 3,716 |
| larch | 8 / 13 | millions | 130 | 3,042 | 2,038 |
| spruce | 3 / 13 | millions | 97 | 2,319 | 1,747 |
| thousand | 16 / 18 | thousands | 331 | 7,154 | 5,761 |
| retro | 19 / 19 | millions | 554 | 12,656 | 7,416 |
| archive | 15 / 16 | millions | 460 | 10,413 | 7,429 |

The following exclusions count numeric tag occurrences within supported tables. The last column counts empty or unsupported tables separately. The selector skips parent tables containing a nested table before counting.

| Group | Tag count or missing label | Unit or scale | Period | Printed amount | Duplicate period | Insufficient values or periods | Unsupported tables |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| fir | 699 | 2,526 | 3,908 | 963 | 2,182 | 76 | 72 |
| larch | 972 | 9,611 | 1,522 | 277 | 1,047 | 88 | 48 |
| spruce | 804 | 12,435 | 1,730 | 322 | 913 | 140 | 10 |
| thousand | 854 | 22,026 | 5,670 | 631 | 1,261 | 170 | 26 |
| retro | 1,756 | 3,594 | 8,980 | 1,943 | 5,669 | 679 | 326 |
| archive | 1,357 | 2,868 | 7,386 | 1,122 | 2,061 | 361 | 177 |

## Comparison

The preparation command checks both original files for each issuer against SHA-256 pins, then verifies a digest over the generated inputs and reference. Before evaluating predictions in each group we froze the references and parsed the supplied regions with Librarian at 8c83614. Each group requires a first-attempt clean receipt for every input. Both projections must agree with the receipt on source and layout digests. The scorer also verifies the TableXtract checkout and model, and hashes both reader executables at start and finish.

The logical metric in record_external_peer.py requires one matching amount under a unique normalized row label, complete column path and required section. Different values under a unique matched key appear as different_value. Extra answers outside the selected keys stay unscored. The Librarian physical metric also checks source position using the original record_external.py scoring rules. Physical and logical metrics treat duplicate labels differently. The physical metric can resolve duplicates by position. The strict figure metric also checks the decimal and contributing cells. Per-table strict position and strict figure counts are cross-checked against the original scorer.

The shared comparison measures recovery from the returned text and its structure. Librarian's adapter uses the first nonempty printed cell for its label and reads signed text with record_external.index and displayed. TableXtract's adapter uses its exported record strings and column paths. Both the logical score and the strict positional score can credit a correct printed field when the reader withholds a decimal. The printed sign on the reference side also uses displayed. It checks absolute magnitude against the visible tagged value. A shared sign-reading bug could survive both sides. The workbook subset supplies a second check within the same filing. The explicit figures_strict score requires the emitted decimal, a unique figure at that position, matching header anchors, ordered contributing cells and a correct signed reading of the concatenated parts.

Each overlap reports the shared matches, fields recovered exclusively by the first or second reader, and misses for both. Within against_peer the second operand is always TableXtract. The issuer summaries show how many companies have a positive, zero or negative net change, the unweighted mean of issuer percentage point differences, and the pooled percentage point difference. For a descriptive sensitivity range, resample whole eligible issuers with replacement 10,000 times using Python random seed 20261227. Compute the pooled difference each time and take sorted observations 250 and 9,750 counting from one. Repeated templates, unequal field counts and the small numbers of issuers limit interpretation. Once a group's findings informed development, further comparisons on that group are regression checks.

## Reproduce

Use a private directory outside the checkout. Each group requires a fresh output directory under that working directory. Set BENCH to the absolute tools/bench path. Set APP to the layout parser at 8c83614, PDFIUM to its PDFium library, FIRST and SECOND to the two records executables, and TX to a clean [TableXtract checkout](https://github.com/context-dot-dev/tablextract/tree/8e5d29663fef26ef8d7f3cb032656dd9105bdc09). This run used Python 3.12.16, lxml 6.1.1, openpyxl 3.1.5, blake3 1.0.12 and Node 24.24.0. Respect SEC fair access when obtaining the originals listed by the first command.

```sh
group=fir  # fir, larch, spruce, thousand, retro, archive
script="$BENCH/record_external_fresh.py"
if [ "$group" = thousand ]; then
  script="$BENCH/record_external_scale.py"
elif [ "$group" = retro ]; then
  script="$BENCH/record_external_retro.py"
elif [ "$group" = archive ]; then
  script="$BENCH/record_external_archive.py"
fi
python3 "$script" sources "$group"
# Place the original files in this directory under the given names.
python3 "$script" prepare "$group"
"$APP" --library "$PWD/private" parse "$PWD/$group/input" -o "$PWD/$group/raw" \
  --pdfium "$PDFIUM" --create-output --words --furniture --link-labels --jobs 1 --json \
  >"$group/parse.jsonl"
python3 "$script" pair "$group" --first "$FIRST" --second "$SECOND" --peer "$TX" >"$group.json"
```

For the combined 2024 Spruce and Thousand sensitivity check, prepare both groups in the same working directory and use their common pair of frozen readers. The helper resamples the 19 eligible issuers together.

```sh
python3 "$BENCH/record_external_confirm.py" --first "$FIRST" --second "$SECOND" --peer "$TX" >spruce-thousand-confirm.json
```

To count associations with a different signed amount under an otherwise unique matching key, use the following aggregate diagnostic.

```sh
python3 "$BENCH/record_external_errors.py" "$group" --reader "$SECOND"
```

## Inline metadata ablation

The reference uses inline XBRL metadata. To check whether its presence affected extraction, run both tools twice on every chosen region. The second input removes every foreign namespace element including inline XBRL wrappers, retaining the text and ordinary HTML descendants. Strip all attributes except an allowlist for table geometry, style, scope and direction. Drop comments and processing instructions and use sequential filenames. Reject any transformation that changes the ordered list of table-cell tags, text strings or spans.

The audit compares the two resulting table arrays for exact decoded equality within each tool. Source and layout hashes are checked against the respective receipts. The outer report carrying those hashes is outside the equality comparison. The audit also compares the ordered sequence of normalized logical fields supplied to the shared scoring function, including every returned value. No reference values enter either parser. The counters describe sensitivity to removing metadata and renaming inputs in this test. Common publisher templates and the underlying document text remain visible.

Use the work directory and environment from the paired check. Each ablation reparses the stripped regions in a fresh temporary directory. The reader argument selects the candidate to compare on the two inputs.

```sh
python3 "$BENCH/record_external_blind.py" "$group" \
  --app "$APP" --reader "$SECOND" --peer "$TX" --pdfium "$PDFIUM"
```

## Sensitivity across all six groups

For a regression inventory, score all six groups with a single frozen reader pair and save the JSON produced by each `pair` command as `$group.json`. The summary verifies the six locks, the TableXtract revision and both reader hashes. It aggregates counts and computes an equal-issuer mean by weighting each group mean by the number of eligible companies in that group. An issuer with a large change can affect this mean even when many issuers have small changes in the opposite direction. Report the counts higher, equal and lower with the mean. The pooled percentage uses field counts directly.

```sh
python3 "$BENCH/record_external_summary.py" --first "$FIRST" --second "$SECOND" \
  fir.json larch.json spruce.json thousand.json retro.json archive.json
```

The first comparisons used successive reader freezes on Fir, Larch, the combined Spruce and Thousand group, Retro and Archive. The first review of Retro showed two different signed amounts under unique logical keys. It informed a later safety revision. The common-reader summary includes this later revision across every group. Its purpose is to check the full accumulated test set. Archive remained reserved for the final freeze. Keep its independent comparison separate.
