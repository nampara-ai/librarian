# U.S. International Transactions

## Source and scope

This independent evaluation covers all of Table 2, U.S. International Trade in Goods, and Table 6, U.S. International Financial Transactions for Direct Investment, in four successive [Bureau of Economic Analysis releases](https://www.bea.gov/data/intl-trade-investment/international-transactions). All figures are in millions of dollars. The workbook, PDF and frozen evaluator determine eligibility. The source preparer had no access to reader output on these files. Freeze the reader policy and these sources before opening any scores. Report later development replays separately.

| Quarter | Release PDF | Workbook | Goods pages | Investment pages |
|---|---|---|---|---|
| 2024 Q3 | [December 2024](https://www.bea.gov/sites/default/files/2024-12/trans324.pdf) | [Excel](https://www.bea.gov/sites/default/files/2024-12/trans324.xlsx) | 9 to 12 | 17 to 18 |
| 2024 Q4 | [March 2025](https://www.bea.gov/sites/default/files/2025-03/trans424.pdf) | [Excel](https://www.bea.gov/sites/default/files/2025-03/trans424.xlsx) | 9 to 12 | 17 to 18 |
| 2025 Q1 | [June 2025](https://www.bea.gov/sites/default/files/2025-06/trans125.pdf) | [Excel](https://www.bea.gov/sites/default/files/2025-06/trans125.xlsx) | 8 to 11 | 16 to 17 |
| 2025 Q2 | [September 2025](https://www.bea.gov/sites/default/files/2025-09/trans225.pdf) | [Excel](https://www.bea.gov/sites/default/files/2025-09/trans225.xlsx) | 8 to 11 | 16 to 17 |

The selected interval is the latest four consecutive available pairs in the acquisition run. Attempts to retrieve the following quarter's PDF and workbook under the December 2025 naming convention returned HTTP 404. Two PDF sizes occur across this series. The 2024 Q3 file uses approximately 1,200 by 1,553 points and the following three use 612 by 792. Release dates and historical observations recur. This is one publisher using two table families. Separate tests are needed for other agencies, corporate reports and scanned statements.

## Source evidence

Each of 1,140 lines has nine slots. The first two hold annual levels. The third reports their change. Five quarterly levels follow under a seasonally adjusted heading and one or more grouped years. The last column reports a quarter change. The goods schedules contain 7,164 reported figures, 775 negative and two zero. The investment schedules contain 3,010 reported figures, 725 negative and 86 additional suppressed positions printed as (D). The fixed denominator is 10,174 across 24 full native pages. Of these, 3,226 amounts appear under account names that recur within the same page after normalization. Distinct line numbers at both margins identify the accounts.

The [preparer](transactions.py) checks every signed amount and suppressed slot against the workbook in printed order with a positional tolerance. It validates the alphanumeric character inventory of the header and verifies the centers of labeled quarters and their parent year spans. Each Poppler transcription must contain the full workbook row, including both line numbers, label, footnotes, separators and signs, after whitespace removal. MuPDF supplies word coordinates and spelling. The slices preserve every MuPDF word and box and every pixel of a Poppler grayscale rendering with its longest side scaled to 800. An exploratory MuPDF RGB comparison differed on the first slice. Full-resolution color fidelity is outside this study. The [source manifest](sources.json) binds the raw archives, pages and answer key. SHA-256 over the sorted compact JSON key is 4de945ddb59f74e7b096a8cc92f70d22f3308f1806dcf67dd0fda318dc11950c.

## Scoring

Require the exact signed decimal at the unique page, account, line and complete ordered heading. Fold case, remove punctuation and whitespace, and ignore a trailing r or p on a date. Preserve period and change qualifiers, including seasonal adjustment. A unique printed label suffices if the reader omits the line. Repeated labels require a numerical prefix or leading line in the stub. A contradictory explicit line fails even on a unique account. Never infer identity by matching an amount. A bare line without the correct label receives no credit. Report all wrong, duplicate, unassigned and outside-key emissions and all claims against suppressed cells. Each arm uses the full denominator.

The [physical scoring contract](../forensic_external/PROTOCOL.md) also tests unique digit support, exact marked spelling, polarity, omission and wrong ownership at the source coordinates. Strict exact requires all printed amount words and no duplicate use of those digits. A zero inversion count is conditional on the located claims. Inspect coverage, unlocated output, and missed negatives alongside that count.

## Replay

Use Python 3.12, openpyxl 3.1.5, PyMuPDF 1.26.6, blake3 1.0.12, lxml 6.1.1, Poppler 25.03 and curl. Run from the repository root using fresh private locations. Preserve the original PDFs, workbooks, sliced pages, labels, source layouts and reader outputs outside the checkout.

```sh
umask 077
T=tools/bench/arb_economic
sha256sum -c "$T/SOURCE.sha256"
python -B "$T/transactions.py" "$WORK"
python -B "$T/check_score.py" "$WORK"
"$EXE" --library "$LIBRARY" parse "$WORK/pdfs" --plain --words --furniture --jobs 2 \
  --pdfium "$PDFIUM" --create-output -o "$LAYOUT" --json
python -B "$T/score.py" "$WORK" --arm prior "$LAYOUT" "$OLD" --arm arbitration "$LAYOUT" "$NEW"
```

The optional overlap screen compares file, normalized page word and grayscale pixel digests with the prior groups listed by overlap.py. Exact screens can miss related sources and revised copies.
