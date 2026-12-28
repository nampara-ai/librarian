# Armenian bank table transfer

Armenian Bank Financials, compiled by Haik Asatryan, CC BY 4.0. Copyright 2026 Haik Asatryan. [Source repository](https://github.com/HaikAsatryan/armenian-bank-financials) and [data license](https://github.com/HaikAsatryan/armenian-bank-financials/blob/a51db3cbafbaeb60ebbe5e813336a2156d0ad40e/LICENSE-DATA). Attribution under [Creative Commons Attribution 4.0 International](https://creativecommons.org/licenses/by/4.0/). This study recomputes derived quantities, checks the printed figures and scores ownership. The author has no role in the scoring. The source PDF and CSVs stay outside this repository. The evaluator uses no upstream program code.

## Source lock

Revision `a51db3cbafbaeb60ebbe5e813336a2156d0ad40e`. All three local Git blob IDs matched the source revision. The evaluator also verifies file SHA-256 digests. The PDF BLAKE3 digest binds both readers to the same file.

| Source | SHA-256 |
| --- | --- |
| [report/armenian-banks-2025.pdf](https://github.com/HaikAsatryan/armenian-bank-financials/blob/a51db3cbafbaeb60ebbe5e813336a2156d0ad40e/report/armenian-banks-2025.pdf) | `9832a24719700cb61bb4083c0f217dda80757909a756d95e5737422e17e26c12` |
| [data/raw.csv](https://github.com/HaikAsatryan/armenian-bank-financials/blob/a51db3cbafbaeb60ebbe5e813336a2156d0ad40e/data/raw.csv) | `f9361a6a63ffad91a5c55f1b17c947cf5101b4ebcccfdca3d877c9b752fb19ff` |
| [data/sources.csv](https://github.com/HaikAsatryan/armenian-bank-financials/blob/a51db3cbafbaeb60ebbe5e813336a2156d0ad40e/data/sources.csv) | `0cc42da2a7492c24d3c783f61cf94bc69b44b5f3f7026a105f3bc4ca8b2390c1` |

This is one born-digital report, one primary table and one template. The 17 issuer rows are related observations. The CSVs and PDF share an author. The arithmetic and printed-label checks are independent of the Librarian reader. This test establishes agreement with the publication. It does not verify underlying issuer filings, subsequent restatements or customer documents.

## Ground truth

Use the 84 unique bank-years and units in the source manifest. Check all 252 accounting identities. Assets equal liabilities plus equity. Profit equals pretax profit less tax. Net interest income equals interest income less interest expense. Recompute FY2025 fields from the published annual values. Use the names printed on page 8 for scoring. The short-name mapping in the evaluator joins the CSV to the reference alone.

| Field | Calculation in printed units | Places |
| --- | --- | ---: |
| Assets | Total assets in thousands of AMD divided by 1,000,000 | 0 |
| Net profit | Profit in thousands of AMD divided by 1,000,000 | 1 |
| ROE | Profit over average equity | 1 |
| ROA | Profit over average assets | 1 |
| Cost/income | Staff and other operating expenses plus separately reported depreciation over core income | 1 |
| Cost of risk | Signed impairment charge over average net customer loans | 2 |
| NIM | Net interest income over average assets | 1 |
| Loans/deposits | Net customer loans over customer deposits | 0 |
| Asset growth | Change in total assets over prior assets | 1 |

All seven ratios are in percentage points. Averages use the FY2024 and FY2025 values. Core income sums net interest, net fees and trading/FX income. If the publisher reports separate fee components alone, subtract fee expense from fee income. Follow the page 11 treatment of depreciation already included in other expenses. Use exact rational arithmetic and round once to the nearest printed grid point. Stop on ties.

The independent Poppler layout check requires the nine page 8 headings, printed bank order by descending assets and all 153 signed strings to agree with the calculations, including signs, grouping, percent marks and decimal places. It also checks the profile headings and values on pages 9 and 10, comprising 136 repeats of page 8 fields and 17 additional deposit balances in billions of AMD. The profile checks validate the source. They add zero prediction targets. Other pages, charts, notes and profile growth annotations remain outside the evaluation.

## Reader scoring

Score every offered value on page 8. A target key is the printed row stub paired with the complete ordered header path. Each expected path has exactly one level. Fold case and whitespace only. Retain punctuation, units and order. Require exactly one candidate with the correct signed decimal value and format (`amount` or `percent`). Multiple candidates count as multiple even when one or all match. An empty value earns no claim. An invalid numeric string under a unique key counts as wrong. Blank keys earn no ownership. Report exact, wrong, multiple and unassigned across the same 153 keys, with 34 monetary and 119 percentage targets. A reader lacking percentage support still faces the full denominator. Its unsupported values may be absent or have the wrong format.

The exact count measures numeric and ownership correctness. Report preservation of printed decimal precision separately, allowing a reader with fixed trailing zeros to retain numeric credit. Count exact values with nonempty numeric word identifiers used once across page 8 claims. This diagnostic cannot establish that a supplied index points to the right text. It requires independent source verification. Report outside-key claims separately. The primary endpoint measures targeted recall. Diagnostic multisets retain repeated signed values and formats when counting partial matches by value alone, by stub or by header. Repeated values can match by coincidence.

## Replay

Use Python 3.12 and Poppler pdftotext 25.03.0. Keep the source directory, raw layouts, projections and logs private. Run once without a projection to verify inputs. Pass each complete reader projection from the same PDF as the second argument. Retain the first aggregate results for all readers.

```sh
umask 077
mkdir "$BANKS"
base=https://raw.githubusercontent.com/HaikAsatryan/armenian-bank-financials/a51db3cbafbaeb60ebbe5e813336a2156d0ad40e
for path in data/raw.csv data/sources.csv report/armenian-banks-2025.pdf
do
    curl --fail --location "$base/$path" --output "$BANKS/${path##*/}"
done
python -B tools/bench/forensics_banks/test_banks.py
python -B tools/bench/forensics_banks/banks.py "$BANKS"
python -B tools/bench/forensics_banks/banks.py "$BANKS" "$PROJECTION"
```
