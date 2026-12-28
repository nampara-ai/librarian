# Third cash flow continuation panel

Four additional pairs cover the remaining comparable continuation pages found in the cached public filings. All opening references existed before this study. The preparer used issuer reports and earlier reference materials and saw no reader projections. The eight native pages preserve source order and physical layout. All four continuations repeat their years. No additional headerless continuation was available in the selected filings.

| ID | Issuer | Physical PDF pages | Fiscal years | Prior targets | New targets | New negatives | New dashes |
|---|---|---|---|---:|---:|---:|---:|
| u0 | Johnson & Johnson | 53 and 54 | 2024, 2023, 2022 | 89 | 49 | 13 | 14 |
| u1 | Southern Company | 64 and 65 | 2025, 2024, 2023 | 98 | 53 | 19 | 4 |
| u2 | NIQ Global Intelligence | 99 and 100 | 2025, 2024, 2023 | 105 | 22 | 2 | 5 |
| u3 | AppLovin | 61 and 62 | 2025, 2024, 2023 | 95 | 11 | 1 | 4 |
| Total | | 8 pages | | 387 | 135 | 35 | 27 |

Report the 135 additional signed targets separately from the 387 opening-page controls. The latter include 200 negatives and 42 associated dash checks. Evidence covers four familiar reports, two physical pages apiece. Tests on unseen issuer families and scans need additional samples.

## Source verification

The [input manifest](inputs.json) locks original source URLs, file hashes, numeric lanes, vertical bounds, line joins, period order and both independent reference digests. The [previous preparation](../instance_parallel/prepare.py) supplies the exact page-copy and transcription logic. See the [first protocol](../instance_pages/PROTOCOL.md) for source coordinates and label anchors. Account and numeric evidence came from native PyMuPDF words checked against Poppler lines and coordinates. Both transcriptions can inherit errors in a shared text layer.

The opening-page labels, signed values and numeric boxes reproduce the [2024](../forensic_future/PROTOCOL.md), [fiscal](../arb_fiscal/PROTOCOL.md) and [2025](../forensic_final/PROTOCOL.md) keys. The older Johnson & Johnson key used PyMuPDF rendering. All current pages were verified using the original and sliced Poppler grayscale rasters. AppLovin required moving the first cut to 356 points to include the word ending a wrapped label. The original transcription placed that word beside a number in the amount lane and failed validation. The revised cut reproduced every previously transcribed account and numeric box. Two separate builds from cached sources reproduced identical PDFs, answer keys and label rectangles.

Johnson & Johnson splits financing details across the page break. Southern Company prints Long-term debt and Short-term borrowings under separate proceeds and redemptions headings. NIQ distinguishes cash held for sale. AppLovin prints a five-line supplemental schedule. The [reference verifier](verify.py) checks 39 decimal identities for financing, net cash movement, discontinued operations and closing balances. It rejects a deliberate year swap in Southern Company's financing detail. It makes no assumption that prior closing balances always equal the next published opening balances. The indices belong to reference verification alone.

[Overlap screening](overlap.json) found four expected opening matches and zero continuation matches against 1,414 prior files by normalized tokens and thumbnail pixels. It included the two previous continuation sets. The run reused cached aggregate signatures. The optional replay below rebuilds those from prior PDF directories. Similar layouts, overlapping publishers and values can persist.

## Replay

Use Python 3.12, PyMuPDF 1.26.6, blake3, Poppler and curl. Select a new private working directory. Keep source reports, pages, labels and projections outside the checkout. Supply prior PDF directories as in the [preceding study](../instance_parallel/PROTOCOL.md), with PARALLEL denoting that study's four two-page files.

```sh
set -eu
umask 077
F=tools/bench/instance_finalpages
sha256sum -c "$F/SOURCE.sha256"
python -B "$F/prepare.py" "$WORK"
python -B "$F/verify.py" "$WORK" | cmp - "$F/verification.json"
python -B "$F/overlap.py" "$WORK" "$DP" "$PARSEBENCH" \
  "$FUTURE" "$ISSUERS" "$EXTERNAL" "$BANK" "$TREASURY" "$CANADA" "$RESERVE" \
  "$FINAL" "$REVIEW" "$HOLDOUT" "$PERIOD" "$FISCAL" "$HARD" "$REPEAT" "$CLOSE" \
  "$LOCKED" "$PAGES" "$PARALLEL" | cmp - "$F/overlap.json"
```
