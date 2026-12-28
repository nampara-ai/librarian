# Annual financing schedules crossing a physical page break

Score all printed signed amounts by account, label rectangle, fiscal year, value and numeric word evidence. Preserve the first run and separate the five continuation pages from the openings. Each continuation has financing operands followed by a subtotal that includes earlier-page rows. The second page omits the annual headings in every pair. Include supplemental schedules, repeated account names and wrapped rows. Count assertions at dash and blank positions separately from amount coverage.

| ID | Consolidated statement | PDF pages | Years | Opening targets | Continuation targets | Continuation negatives | Dashes | Blanks |
|---|---|---|---|---:|---:|---:|---:|---:|
| h0 | Ventas | 108, 109 | 2025 to 2023 | 108 | 30 | 12 | 0 | 0 |
| h1 | PG&E Corporation | 81, 82 | 2025 to 2023 | 91 | 56 | 21 | 22 | 0 |
| h2 | Pacific Gas and Electric Company | 88, 89 | 2025 to 2023 | 90 | 53 | 22 | 10 | 0 |
| h3 | NexPoint Real Estate Finance | 100, 101 | 2023 to 2021 | 95 | 76 | 34 | 66 | 2 |
| h4 | Assurant | 81, 82 | 2024 to 2022 | 109 | 24 | 11 | 0 | 0 |
| Total | Four reports | Ten pages | | 493 | 239 | 100 | 98 | 2 |

Opening pages contain 250 negatives and 77 dashes. The last two columns cover continuation pages. The first four pairs cover three additional issuer families. PG&E Corporation and its utility subsidiary share a report, layout and many printed amounts. Keep them together when discussing independence. Assurant is a temporal check. Its [2025 filing](../instance_parallel/PROTOCOL.md) was in development. The earlier report repeats two years of amounts and breaks at a different financing row. The additional issuer families account for 215 of the 239 continuation amounts.

## Source selection

Two independent source preparation efforts located public reports by searching for financial filings and checking native page text. The separate dot-leader search supplied the Ventas and PG&E source URLs and page numbers. This panel's preparer screened [118 additional URLs](acquisition.json), retaining successful report fingerprints and curl failure codes. Sixteen transfers failed with code 22 and three exceeded the size limit. Screening used three successive versions. Each sought three years near the start of a page mentioning cash flow activities followed by another page mentioning cash flow details with no adjacent annual years near its top. Version A required parenthesized amounts on both pages. Version B allowed a continuation with nine numeral groups. Version C also relaxed the minimum number of parenthesized amounts on the first page and widened the search area around the three years. Inspection of the 19 candidate page pairs retained the two actual consecutive consolidated cash flow statements. The other pairs included discussions, one-page statements followed by accounting notes, and supplementary reconciliations. This targeted search cannot measure prevalence. Selection, lane cuts, row joins and reference verification used no reader predictions.

The [manifest](inputs.json) fixes URLs, hashes, page numbers, fiscal years, row bands, line joins and horizontal cuts. [Preparation](prepare.py) reuses the [two-page source builder](../instance_parallel/prepare.py). PyMuPDF and Poppler must agree on accounts and signed rows. The original and extracted pages must have matching reference entries and matching grayscale renderings. Repeated preparation from the same publisher files reproduced the labels and amounts byte for byte. Shared errors in the native text layer remain possible.

The [reference verifier](verify.py) checks page identity, label order and the nearest label rectangle for every printed mark. Adjacent PG&E caption bounds overlap by 0.07 PDF points at a line break. The admissible box overlap is below 0.1 point. One Assurant caption and its amounts sit on consecutive baselines. Each amount center must have a unique closest label rectangle within one amount height. Those reference geometry rules apply to key validation alone.

The [verification results](verification.json) include 91 decimal identities. They cover operating, investing and financing subtotals, net cash movement, closing balances, adjacent fiscal years and restricted cash. Each pair reconciles under a unique mapping of the three continuation columns to the opening years. The other 25 permutations across the five pairs fail the financing equation. NexPoint uses long dotted leaders and prints 416 in the first lane for proceeds received from mortgages payable. The other two cells are empty. Only printed amounts enter reference sums. Two financing identities in this pair involve those empty positions. They provide no evidence of printed zeroes or dashes. A policy requiring every term to carry a mark should withhold the affected inference.

The [overlap screen](overlap.json) found zero exact normalized token or thumbnail matches on any of the ten pages against 200 DP files, 1,010 ParseBench files and 236 prior financial samples. This used cached signatures for earlier sets. Cross-year overlap, near-duplicates and shared designs remain relevant.

## Reproduction

Use Python 3.12, PyMuPDF 1.26.6, blake3, Poppler and curl from the repository root. Set WORK to a new private directory outside the repository. The optional final command rebuilds prior signatures from the PDF directories described by [the preceding continuation protocol](../instance_finalpages/PROTOCOL.md) and subsequent instance panels. Keep originals, slices, references and reader projections in private storage.

```sh
set -eu
umask 077
F=tools/bench/instance_header9
sha256sum -c "$F/SOURCE.sha256"
python -B "$F/prepare.py" "$WORK"
python -B "$F/verify.py" "$WORK" | cmp - "$F/verification.json"
python -B "$F/overlap.py" "$WORK" "$DP" "$PARSEBENCH" \
  "$FUTURE" "$ISSUERS" "$EXTERNAL" "$BANK" "$TREASURY" "$CANADA" "$RESERVE" \
  "$FINAL" "$REVIEW" "$HOLDOUT" "$PERIOD" "$FISCAL" "$HARD" "$REPEAT" "$CLOSE" \
  "$LOCKED" "$PAGES" "$PARALLEL" "$FINALPAGES" "$FRESH" "$REPLICATION" \
  "$FINALFRESH" "$LEADERS" | cmp - "$F/overlap.json"
```
