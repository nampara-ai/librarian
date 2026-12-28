# Comparative cash flow replication

This is a second round of blind adjudication. The sampling frame comprises publisher-hosted annual reports with native cash flow schedules. We attempted [17 distinct URLs](acquisition.json) after removing previously used publisher IDs. Two exceeded the 12 MB file limit and one returned an HTTP error. The panel includes every retrieved issuer and the main cash flow page from every report. This is a convenience sample. Keep reader versions and arbitration rules fixed before opening results. The reference author used the source reports alone.

| ID | Issuer | PDF page | Fiscal years, left to right | Rows | Eligible | Negative |
|---|---|---:|---|---:|---:|---:|
| x000 | Netflix | 44 | 2025, 2024, 2023 | 32 | 89 | 38 |
| x001 | Uber Technologies | 82 | 2023, 2024, 2025 | 34 | 97 | 48 |
| x002 | Walt Disney | 78 | 2025, 2024, 2023 | 35 | 93 | 42 |
| x003 | Costco Wholesale | 45 | 2025, 2024, 2023 | 31 | 89 | 36 |
| x004 | Carrier Global | 68 | 2025, 2024, 2023 | 42 | 123 | 62 |
| x005 | PHINIA | 50 | 2024, 2023, 2022 | 22 | 52 | 30 |
| x006 | BlackRock | 83 | 2025, 2024, 2023 | 47 | 131 | 56 |
| x007 | Mosaic | 138 | 2025, 2024, 2023 | 48 | 122 | 57 |
| x008 | United Rentals | 70 | 2025, 2024, 2023 | 37 | 101 | 48 |
| x009 | Quest Diagnostics | 90 | 2025, 2024, 2023 | 28 | 83 | 39 |
| x010 | Progressive | 57 | 2025, 2024, 2023 | 37 | 93 | 41 |
| x011 | EverQuote | 44 | 2025, 2024, 2023 | 34 | 84 | 27 |
| x012 | Baker Hughes | 67 | 2025, 2024, 2023 | 31 | 87 | 41 |
| x013 | Hormel Foods | 51 | 2025, 2024, 2023 | 39 | 108 | 42 |

## Reference contract

The [manifest](inputs.json) ties the complete key to the source PDFs by URL, SHA-256, physical page, horizontal cuts, vertical bounds, printed year order and explicit joins. Each arm receives the entire single page in source coordinates. The selected page for Uber is the first page of the statement. A separate comparison of reports would require additional pages.

The [preparer](prepare.py) follows the [first wave layout protocol](../arb_hard/PROTOCOL.md). Each reference line must match up to three contiguous Poppler lines in physical reading order, including every amount and the full account after whitespace normalization. Explicit joins group wrapped accounts and displaced amounts. Carrier Global has a first-column debit printed lower than the two adjacent amounts and a separate amount row between two lines of an account. The label and amounts come from separate geometric lanes. Baker Hughes has single alphabetic glyphs overprinted inside longer words. A letter wholly contained by another word on the same baseline can be suppressed in the stub if the longer word contains it and the complete line passes the independent transcription check.

Every amount and absence must independently agree with Poppler in its column, within five points of the digit centers. The check disregards isolated dollar signs. Progressive contains embedded tab characters. Poppler can return one word box spanning the stub and multiple values. If the initial lane check fails on a tabbed row, a physical clip of that lane from Poppler must reproduce the exact text. Preparation compares source and isolated pages by Poppler grayscale rendering and reruns both text checks. Two decoders of a shared text layer can share its defects.

## Scoring

The [existing scorer](../forensic_issuers/PROTOCOL.md) tracks account, fiscal year, printed polarity and amount, with separate physical support checks. The 497 monetary rows contain 1394 signed amounts. Repeated normalized accounts exclude 42 from the primary denominator. Report exact and exact_supported over all 1352 eligible amounts, including 607 negatives, plus duplicate, wrong, unresolved, unsupported and off-key claims. Monitor all 97 eligible dash slots. [Verification](verify.py) exercises missing positions, polarity inversions, duplicate claims and ambiguous years. Retain empty projections. These are within-page endpoints. The inventory does not test document-wide completeness.

Two independent builds from cached sources reproduced identical page files and key bytes. The [overlap screen](overlap.json) found zero exact matches for source files, normalized token multisets and grayscale thumbnails against 200 DP-Bench, 1,010 ParseBench and 163 earlier financial files, including all 20 first-wave pages. Template and reporting-convention overlap remain possible.

## Replay

Use the [previous setup](../forensic_final/PROTOCOL.md) with a new private directory and the earlier PDF input directories named below. Keep the reports, keys and individual projections private. Use identical native layouts for each arm.

```sh
umask 077
F=tools/bench/arb_repeat
sha256sum -c "$F/SOURCE.sha256"
python -B "$F/prepare.py" "$WORK"
python -B "$F/verify.py" "$WORK"
python -B "$F/overlap.py" "$WORK" "$DP" "$PARSEBENCH" \
  "$FUTURE" "$ISSUERS" "$EXTERNAL" "$BANK" "$TREASURY" "$CANADA" "$RESERVE" \
  "$FINAL" "$REVIEW" "$HOLDOUT" "$PERIOD" "$FISCAL" "$HARD"
python -B "$F/score.py" "$WORK" --arm base "$LAYOUTS" "$BASE" --arm candidate "$LAYOUTS" "$TEST"
```
