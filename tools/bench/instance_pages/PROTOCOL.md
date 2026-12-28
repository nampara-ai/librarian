# Consecutive corporate cash flow pages

This is a within-report continuation trial. The four cached annual reports were selected for consecutive statements that run across a page break. The nine complete native pages are in publisher order. The four opening pages appeared individually in [arb_locked](../arb_locked/PROTOCOL.md) and [arb_close](../arb_close/PROTOCOL.md). All five continuations were outside those comparisons. The preparer had access to the signed source reports, the existing reference protocols and the opening-page answer keys. The preparer saw no reader predictions.

| ID | Issuer | Physical PDF pages | Years | Prior opening amounts | Additional amounts | Additional negatives | Additional dashes |
|---|---|---|---|---:|---:|---:|---:|
| d0 | Virtu Financial | 84 to 86 | 2019, 2018, 2017 | 102 | 44 | 16 | 10 |
| d1 | Guardant Health | 104 to 105 | 2025, 2024, 2023 | 82 | 40 | 7 | 8 |
| d2 | Aptiv | 75 to 76 | 2025, 2024, 2023 | 82 | 42 | 26 | 18 |
| d3 | Verisk Analytics | 55 to 56 | 2025, 2024, 2023 | 84 | 66 | 30 | 9 |
| Total | | 9 pages | | 350 | 192 | 79 | 45 |

The opening group has 155 negatives, 75 dashes and one true blank. Report the continuation endpoint separately. All 221 rows across the combined slices contribute 542 signed targets and 121 monitored absences. Use the physical page number within the slice, account instance, period and source support. Other statements, notes and the remaining pages of each report fall outside this trial.

## Reference

The [manifest](inputs.json) supplies the original URLs, hashes, first pages, column cuts, row bands, wrapped lines and both answer digests. The exact source of each slice is checked by BLAKE3. Every page is checked against the publisher's Poppler rendering. Two independent transcriptions of the same underlying native text use PyMuPDF word coordinates, Poppler line order and Poppler lane coordinates. Signed values and account text must agree. Both extractors can inherit defects in a shared text layer. The sliced pages must reproduce all source references and account rectangles. The opening pages reproduced the rows, years and rendered page hashes in the earlier answer keys. An independent rebuild reproduced all four PDF slices, the reference and the label rectangles byte for byte.

The reference JSON uses keys of the form d0@2 for the second physical page of the first slice. Each entry contains rows, years, raster_sha256 and source_blake3. The label_boxes.json sidecar uses the same keys and row order. Each rectangle encloses the printed description including any dot leaders, with coordinates in PDF points from the upper left. Source annotations serve evaluation alone.

Virtu's middle page has four financing rows and a page number. There is no local period heading. The two adjacent pages print the same three fiscal years. The continuation retains the first page's column cuts. The reference includes all nine signed values and three dashes on this page. Guardant prints the same account name Other on the opening and continuation pages. Aptiv repeats a separate dated heading above supplemental noncash activity. Verisk uses signed decimals.

[Reference checks](verification.json) include 44 exact decimal identities. Financing components sum to the printed subtotal in each year. For Virtu, six rows on the opening page, four on the middle page and four on the last page form this subtotal. For Guardant the components span two pages. Operating, investing, financing and exchange-rate effects sum to the change in cash. Opening cash plus that change equals closing cash. Each earlier closing amount agrees with the next opening balance. Swapping two amounts on the page with no local years fails the financing check. These identities validate the transcribed source. They do not supply inputs to the reader.

[Screening](overlap.json) compared page token multisets and thumbnail pixels with 1,406 earlier files. The four opening pages matched both historical signatures as expected. The five continuations had zero exact matches. The screening reused cached aggregate signatures for the previously inventoried sets. The command below can rebuild them from local PDFs. Similar designs and correlated disclosures remain. These are familiar publishers with new pages.

## Replay

Use Python 3.12, PyMuPDF 1.26.6, blake3, Poppler and curl. Create a new private directory for WORK. Keep the source files, sliced PDFs, labels and predictions outside the checkout. The overlap inputs are prior PDF directories from the [opening protocol](../arb_locked/PROTOCOL.md) plus the final seven opening slices.

```sh
set -eu
umask 077
F=tools/bench/instance_pages
sha256sum -c "$F/SOURCE.sha256"
python -B "$F/prepare.py" "$WORK"
python -B "$F/verify.py" "$WORK" | cmp - "$F/verification.json"
python -B "$F/overlap.py" "$WORK" "$DP" "$PARSEBENCH" \
  "$FUTURE" "$ISSUERS" "$EXTERNAL" "$BANK" "$TREASURY" "$CANADA" "$RESERVE" \
  "$FINAL" "$REVIEW" "$HOLDOUT" "$PERIOD" "$FISCAL" "$HARD" "$REPEAT" "$CLOSE" "$LOCKED" \
  | cmp - "$F/overlap.json"
```
