# Second continuation test

Four physical page pairs from public corporate cash flow statements test adjacent pages under a second set of conditions. Source preparation used publisher documents, the earlier opening-page protocols and reference keys. The preparer saw no reader predictions. New pages come from familiar reports. The [previous consecutive-page trial](../instance_pages/PROTOCOL.md) used different issuers.

| ID | Issuer | Physical PDF pages | Fiscal years in order | Opening amounts | Continuation amounts | Continuation negatives | Continuation dashes |
|---|---|---|---|---:|---:|---:|---:|
| e0 | Loews | 104 and 105 | 2025, 2024, 2023 | 76 | 36 | 24 | 0 |
| e1 | Assurant | 83 and 84 | 2025, 2024, 2023 | 77 | 47 | 32 | 4 |
| e2 | Great Elm Group | 32 and 33 | 2025, 2024 | 70 | 29 | 10 | 3 |
| e3 | Uber Technologies | 82 and 83 | 2023, 2024, 2025 | 97 | 13 | 0 | 2 |
| Total | | 8 pages | | 320 | 125 | 66 | 9 |

The 127 opening rows have 320 targets, 156 negatives, 19 dashes and two true blanks. The 50 rows on the continuations add 125 signed targets. Each pair keeps the original sequence and full page area. Report the 125 additional targets separately from the 320 opening controls. This sample gives no estimate of general performance on new issuers or scans.

## Independent ownership and arithmetic

Assurant's second page continues investing details without reprinting the fiscal years. Its three amounts per row align with the lanes on page 83. The signed investment subtotal reconciles across the page break for each year. Some descriptions repeat with different meanings across the two pages. Loews uses the same normalized Other, net label on separate pages. Great Elm prints two years, repeats totals across continuing and consolidated operations, and has a separate reconciliation after prose. Both numeric regions are included. Uber uses ascending years and has five rows on the continuation.

The [input manifest](inputs.json) fixes publisher URLs, original SHA-256 hashes, opening pages, periods, range cuts, baseline groupings and both key digests. The first pages reproduce the earlier source rows, years and render hashes from [arb_hard](../arb_hard/PROTOCOL.md), [arb_close](../arb_close/PROTOCOL.md) and [arb_repeat](../arb_repeat/PROTOCOL.md). Each page is assigned to its slice by BLAKE3 and to a page-specific entry in truth.json, such as e1@2. Account rectangles have the same page and row order in label_boxes.json. Follow the [first continuation protocol](../instance_pages/PROTOCOL.md) for physical coordinates and evidence. The two PDF transcriptions can share text-layer errors. Two independent preparations from cached sources produced byte-identical slices, labels and answer keys.

The [verification record](verification.json) contains 51 exact decimal checks. They cover financing detail, net cash movement, closing balances, successive-year carry, investment components, repeated subtotals and reconciliation. The checks derive chronology from the printed year sequence. Swapping two decimal values in the first row of Assurant's page 84 was detected by the cross-page investment subtotal. All equation positions belong exclusively to the reference validator.

[Overlap screening](overlap.json) found four opening-page matches on both normalized page tokens and grayscale pixels among 1,410 prior files. There were zero continuation matches. Cached signatures covered DP-Bench, ParseBench and the earlier financial comparison groups. The replay command can recompute these sets from the PDF directories in the [first continuation study](../instance_pages/PROTOCOL.md), adding its four page-pair or three-page slices as PAGES. Similar templates, recurring values and publisher overlap remain.

## Reproduction

Use Python 3.12, PyMuPDF 1.26.6, blake3, Poppler and curl. WORK is a new private directory. Keep PDFs, annotations and projected records outside the repository.

```sh
set -eu
umask 077
F=tools/bench/instance_parallel
sha256sum -c "$F/SOURCE.sha256"
python -B "$F/prepare.py" "$WORK"
python -B "$F/verify.py" "$WORK" | cmp - "$F/verification.json"
python -B "$F/overlap.py" "$WORK" "$DP" "$PARSEBENCH" \
  "$FUTURE" "$ISSUERS" "$EXTERNAL" "$BANK" "$TREASURY" "$CANADA" "$RESERVE" \
  "$FINAL" "$REVIEW" "$HOLDOUT" "$PERIOD" "$FISCAL" "$HARD" "$REPEAT" "$CLOSE" \
  "$LOCKED" "$PAGES" | cmp - "$F/overlap.json"
```
