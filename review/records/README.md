# Table evidence and financial records

27 December 2026. Private engineering trial on top of Root's Studio branch at `184bbfd`. The ordinary parser, Studio editor, OCR configuration, Markdown and layout format keep their previous behavior. Review this feature as a separate read-only operation.

[Second trial](transfer/README.md) covers calendar headings in Excel, new annual statements, conflicts between PDF readings, regression checks and operating costs. The results below describe the first trial.

## Try it

Run in a private scratch directory. Use a fresh output path. Native PDF extraction uses the existing PDFium installation. No language model, new runtime dependency or remote service participates in the projection.

```sh
umask 077
librarian parse statement.pdf -o statement-output --create-output --words --json >receipt.json
librarian records statement-output/statement.layout.json --check-bands >review.json
librarian records --schema >records.schema.json
```

For an automated caller supply `--expect-layout` with the trusted receipt's `layout_blake3`. Preserve the original PDF, receipt and exact layout alongside the review. Use the schema and [format notes](../../docs/PARSING_FOUNDATION.md#34-table-records) before consuming a record. Omit `--check-bands` for other formats. Native and WebAssembly clients can send the same operation through `table_records`.

## What to inspect

A ledger can keep every word and still associate the right amount with the wrong year. Each raw cell in this report has a physical address. Repeated labels remain distinct. Follow the printed column path and section back to their source cells. For a decimal, inspect the contributing columns in `parts`, including the original sign and parentheses. Interpret units and scale manually. A missing entry carries no implied zero.

For a sparse native table, `--check-bands` provides a second reading. It uses the original word IDs, continuous vertical rules and baseline agreement independently of the parser's row and column assignments. It retains unsupported amounts, lists unmatched labels and flags disagreements. Always consult the raw cells as well. A missing band gives no assurance. The method requires the parser to find the table first.

An arithmetic check can show that swapping two entries would balance a block. A uniquely balancing pair is still a hypothesis. A one-cent difference triggered review. Two offsetting errors passed the totals test. The report performs no corrections. Keep an explicit human decision before financial posting, publication or use as legal evidence.

### Example of a review decision

In a synthetic two-year statement Acme shows $200 and $100, Beta shows $250 and $220, and the printed totals are $350 and $420. Adding the two detail rows gives $450 and $320. The report marks a $100 excess and a $100 shortfall. Exchanging the two Acme amounts would reconcile the columns. It identifies row 1 and columns 1 and 2 and leaves the printed figures intact. When two rows could each explain the same difference, the report withholds that suggestion.

## Experiments

The [initial protocol](PLAN.md) preceded scoring. Each later experiment used another development group and independently reserved inputs. Earlier groups became regression checks after their first aggregate report. Keep cohort results separate. The fiscal and footnote tests used an isolated build of the production records module against the receipt-checked layouts. The portable and PDF checks also exercise complete CLI builds. The PDF tests require different fields from the HTML tests.

| Check | Result | Boundary |
| --- | --- | --- |
| [Sparse ledger challenge](CHALLENGE.md) | 351 to 374 correct links of 374 and 18 of 18 displaced amounts withheld | 30 synthetic native PDFs, one generator. On six additional boundary cases, broken rules and wrapped labels sharply reduced coverage |
| [Grouped financial PDF headers](PDF.md) | 196 to 260 correct source associations of 260 | 12 reserved pages from three synthetic families with repeated renderings |
| [Common PDF JSON fields](PDF.md) | Librarian 260 of 260, TableXtract 132 of 260 | Both recovered 200 of 200 on the development half. Orientation and full header paths matter |
| [Duplicate heading control](PDF.md) | Librarian retained 12 of 12 amounts and flagged the collision. TableXtract returned 8 | One deliberately constructed PDF with Cash, Cash and Cash (2) |
| [Official employment statistics](PDF.md) | Both Librarian readings recovered 45 of 426 complete rows including paths, and 298 of 426 ordered value vectors | 13 BLS tables. Differences between the HTML and printed editions can affect exact matches |
| [DP-Bench Fast](DP.md) | Both Librarian builds scored 91.40 overall on all pages and 89.11 on the reserved half. Nutrient archive scored 88.51 and 89.39 | 200 PDF inputs. Zero change to the standard Markdown and layouts after removing timings. No new ParseBench or OCR claim |

### Annual reports

The [filing report](EXTERNAL.md) describes the source selection, exclusions, period and sign rules, and reproduction commands. The input is an original HTML table excerpt. These checks cover eligible items within those excerpts. They give no estimate of discovering all relevant tables in an arbitrary document.

These are the final comparable logical field counts. A match requires a unique field key and the signed value. Repeated labels may require section context. The earlier groups below are cumulative regression results. The five newest issuers were held back for the fourth version. The third sample uses the separately locked visible-text normalization described in the report. A zero-width space in an empty cell had created phantom rows in the first scorer. The report retains both scorings.

| Source cohort | Eligible | Librarian | TableXtract |
| --- | ---: | ---: | ---: |
| First six reserved issuers | 3,657 | 2,598 | 3,346 |
| Four subsequent DFIN issuers | 2,302 | 2,072 | 2,162 |
| Five final issuers | 2,954 | 2,081 | 2,265 |

TableXtract leads all three filing groups. Section identity and the path from a group heading to a leaf still need work. The four-issuer DFIN experiment raised the number of exact signed decimals with source parts and correct context from 746 to 1,085. This is a separate measure of machine-readable numeric coverage. Retain raw values and route uncertain amounts to review.

### Reliability

On six public PDF collections with a 60-second limit, the control recorded one timeout and the first candidate recorded two. Each refused 58 files. No worker crash or accounting failure was observed. Both builds completed both timeout cases in isolation with a 240-second limit. The original timeout gate failed. Four alternating pairs of debug builds also showed 5.3% higher median elapsed time on 200 pages, with a wide interval spanning zero. Speed parity remains open. [The run log](DP.md#regression-collections) records the debug builds, load, refusals and replay times.

### Revision map

| Revision | Change |
| --- | --- |
| `184bbfd` | Control at the tip of Studio PR 123 when this work started |
| `235bd08` | Initial protocol |
| `c4bbe80` | Native and portable reports, grouped columns, rows, signed decimals, arithmetic diagnostics |
| `4846e7c` | Optional independent sparse ledger evidence |
| `36edca4` | Repeated measures under periods and accounting suffixes |
| `8c83614` | Footnoted periods and stacked labels |

[TableXtract](https://github.com/context-dot-dev/tablextract/tree/8e5d29663fef26ef8d7f3cb032656dd9105bdc09) inspired the row roles and explicit header paths. This implementation uses Librarian's Rust layout types and its own source indexing, geometry and arithmetic checks. The comparison scripts run TableXtract separately. No peer code, inputs, predictions or model files are distributed here.

### Recommendation for integration

Use the optional view for review and diagnosis. Of the 864 incomplete source associations in the newest filings, 78 failed on fiscal year, 747 on other parts of the header path and 39 on section identity. Prioritize linking each physical amount to its full printed header hierarchy before expanding the arithmetic rules. Show the source crop, original cell, independently aligned words and any total disagreement together in Studio. Keep any accepted edit in Studio's existing review history. Test whole, unseen statements, repeated names, missing pages, merged headers, units, subtotals, scans and column breaks before considering unattended use. Track wrong associations, missing associations and refusals separately.

See [native and portable checks](PORTABLE.md) for local costs, digest checks and implementation verification.

A later Studio change at `02e0842` adjusts the Intel Mac build timeout. A local Git merge simulation against that revision had no conflicts. The working branches stay separate.
