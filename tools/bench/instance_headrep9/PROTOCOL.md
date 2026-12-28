# Headerless cash flow replication across several kinds of page break

The [reference manifest](inputs.json) fixes eight consecutive page pairs from seven annual reports. Report the five pairs from four additional corporate families separately from the three temporal checks. Report openings separately from continuations. Include every signed target with physical account and cell evidence. Count claims at dashes and empty positions. Preserve every withheld target in the denominator.

| ID | Reporting entity | Physical pages | Fiscal years | Opening targets | Continuation targets | Continuation negatives | Continuation dashes | Continuation blanks |
|---|---|---|---|---:|---:|---:|---:|---:|
| r0 | 1st Source Corporation | 61, 62 | 2021 to 2019 | 100 | 52 | 13 | 2 | 0 |
| r1 | Apartment Income REIT Corp. | 107, 108 | 2021 to 2019 | 86 | 44 | 29 | 10 | 0 |
| r2 | Apartment Income REIT, L.P. | 117, 118 | 2021 to 2019 | 86 | 45 | 30 | 9 | 0 |
| r3 | Taylor Morrison Home Corporation | 60, 61 | 2021 to 2019 | 112 | 20 | 7 | 13 | 0 |
| r4 | MVB Financial Corp. | 70, 71 | 2020 to 2018 | 141 | 24 | 0 | 9 | 0 |
| r5 | PG&E Corporation | 111, 112 | 2021 to 2019 | 88 | 43 | 16 | 17 | 0 |
| r6 | Assurant, Inc. | 91, 92 | 2018 to 2016 | 108 | 50 | 19 | 13 | 0 |
| r7 | NexPoint Real Estate Finance | 102, 103 | 2024 to 2022 | 95 | 86 | 45 | 65 | 2 |

The four additional families contribute 185 continuation targets including 79 negatives. The two Apartment Income entities share the same report, many amounts and most of their geometry. The 179 temporal continuation targets include 80 negatives. The PG&E and Assurant years are disjoint from the [previous panel](../instance_header9/PROTOCOL.md). NexPoint repeats two earlier years. Across all eight pairs there are 816 opening targets including 377 negatives, 176 dashes and four blanks. Those absences are separate from the 816 signed targets.

## Acquisition and exposure

[Acquisition](acquisition.json) lists 177 candidate PDF URLs discovered through annual report searches. The acquisition process attempted one report per additional publisher ID and separately targeted earlier or later filings for the preceding panel. IDs 40 through 58 are the temporal search. There were 28 curl HTTP failures and three size refusals at the 23 MB transfer limit. The remaining 146 files yielded 46 candidate breaks across 38 files. The screen searched Poppler text for an opening cash flow reference, parenthesized numbers, three years and a subsequent page with cash flow text and numeric detail that omitted an adjacent pair of years near its top. Screening is incomplete by design.

Manual source inspection retained the five new-family pairs with a compatible common lane partition. SmartStop Self Storage REIT pages 89 and 90 shifted the entire supplemental schedule, leaving no common cut between neighboring columns for the existing reference builder. Other candidates included accounting notes, management commentary and one-page statements. The temporal checks use PG&E's earliest sampled parent-company split financing detail with a later subtotal, Assurant's oldest sampled headerless continuation and NexPoint's later filing with a single financing operand before the break. This convenience sample targets varied page breaks. The preparer saw no predictions and ran no candidate extraction.

[Overlap screening](overlap.json) compared all sixteen physical pages with 200 DP files, 1,010 ParseBench files and 250 financial samples, including the first headerless and both current dot-leader panels. There were no exact matches by normalized tokens or grayscale thumbnail. The screen reused cached earlier signatures. Repeated families and repeated values remain present.

## Independent source checks

The [builder](prepare.py) checks rendered slices and compares PyMuPDF words with Poppler text and positions. In both Apartment Income openings PyMuPDF combines a closing parenthesis and the next column's currency sign. The initial reference failed the lane check. The revised builder requires physically separated parenthesis and dollar glyphs inside the same native token bounds and rechecks the lane assignment against Poppler. This touches reference preparation alone. Shared native text errors can survive both libraries. Two private builds from the same originals reproduced identical references and label boxes.

The [verification record](verification.json) covers 151 exact decimal checks on the reference figures, including operating, investing and financing detail, net movement, opening and closing cash, prior-year continuity, adjustments, discontinued operations and restricted cash. Independent checks on the keyed figures are distinct from the parser's evidence. The [verifier](verify.py) evaluates all six assignments of the second page to the opening periods for each statement.

* For r0 the second page opens at financing activities. The operating and investing totals connect across the break through net cash movement.
* For r1, r2 and r5 the financing detail is split between pages. Each financing total reconciles under a unique mapping. The two Apartment Income statements show how a partnership and parent can have nearly identical balances.
* For r3 a closing cash figure at the start of the second page reconciles directly to opening cash plus net movement.
* For r4 the second page is supplementary. Its column alignment and document sequence support the transcription. All six permutations survive the available arithmetic. This is a control for policies requiring arithmetic evidence.
* For r6 the first amount row on the second page is the investing subtotal. Several years appear in footnote prose under the table. The amount lanes have no year headings.
* For r7 the financing subtotal permits two permutations. Only the first year has a printed numeric financing operand before the break. Net cash movement uniquely resolves the periods using the earlier operating and investing totals. The schedule includes physically blank positions. Reference sums use observed operands and retain blanks in the key. They cannot certify an unprinted value.

Across seven pairs, 35 incorrect mappings fail the selected equations. The supplemental control remains separate. Exact arithmetic does not establish physical ownership on its own.

## Replay

Use Python 3.12, PyMuPDF 1.26.6, blake3, Poppler and curl. Supply a new private WORK path. Retain sources, slices, references and projections outside version control. The final optional command rebuilds the prior signatures using the PDF folders in the [first panel](../instance_header9/PROTOCOL.md) plus HEADER9, DOTS9 and DOTREP9.

```sh
set -eu
umask 077
F=tools/bench/instance_headrep9
sha256sum -c "$F/SOURCE.sha256"
python -B "$F/prepare.py" "$WORK"
python -B "$F/verify.py" "$WORK" | cmp - "$F/verification.json"
python -B "$F/overlap.py" "$WORK" "$DP" "$PARSEBENCH" \
  "$FUTURE" "$ISSUERS" "$EXTERNAL" "$BANK" "$TREASURY" "$CANADA" "$RESERVE" \
  "$FINAL" "$REVIEW" "$HOLDOUT" "$PERIOD" "$FISCAL" "$HARD" "$REPEAT" "$CLOSE" \
  "$LOCKED" "$PAGES" "$PARALLEL" "$FINALPAGES" "$FRESH" "$REPLICATION" \
  "$FINALFRESH" "$LEADERS" "$HEADER9" "$DOTS9" "$DOTREP9" | cmp - "$F/overlap.json"
```
