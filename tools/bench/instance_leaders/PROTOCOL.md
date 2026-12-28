# Targeted transfer across dot leaders

This additional test uses three previously unscored income and earnings statement pages from annual reports whose cash flow pages had already been examined. It probes the handling of a specific hazard on related native layouts. All three issuers, reports and accounting conventions are familiar. Do not pool these results with independent issuer confirmation. The source preparer saw no parser outputs or predictions.

## Selection and exposure

I searched cached reports of VICI Properties, Masco, HCA Healthcare, Texas Roadhouse and Jefferies Financial Group for pages with multiple dot runs and both 2024 and 2023 in the native text. I targeted income and earnings statements with dated columns. HCA yielded no such long-leader income statement in that screen. Masco pages 47 and 48 each have a subtotal with three printed values and no caption. The physical label contract requires a printed owner on every row. Both Masco pages failed preparation and are excluded in full. The three retained pages cover all referenceable rows on the selected statements.

| ID | Report | Page | Earlier cash flow | Rows | Amounts | Negative | Repeated-label amounts | Dashes |
|---|---|---:|---|---:|---:|---:|---:|---:|
| w000 | VICI Properties Inc. | 83 | [85](../instance_finalfresh/PROTOCOL.md) | 32 | 94 | 17 | 18 | 2 |
| w001 | Texas Roadhouse | 173 | [175](../instance_replication/PROTOCOL.md) | 25 | 75 | 0 | 12 | 0 |
| w002 | Jefferies Financial Group | 62 | [65](../instance_fresh/PROTOCOL.md) | 35 | 102 | 5 | 12 | 3 |
| Total | | | | 92 | 271 | 22 | 42 | 5 |

The [manifest](inputs.json) fixes report URLs, hashes, physical pages, row bands, cuts, joins and both canonical reference digests. All pages present 2025, 2024 and 2023. The Jefferies statement includes a wrapped caption containing additional dollar amounts. Its source join and first lane cut preserve those amounts in the caption. No numeric cell is inferred from those words.

## Evidence and risks

The [source profile](profile.json) counts consecutive dots after removing whitespace in the printed account. Of 92 rows, 89 have a run of at least six dots. Those rows carry 262 of 271 signed values. This includes separate period tokens on Texas Roadhouse and long dotted strings on the other statements. All 271 amounts contribute to the primary score. Monitor the five dash positions too. The dot count is descriptive and plays no role in selection by the reader.

Each page has basic and diluted amounts for per-share earnings and for share counts. VICI also prints net income twice with the same values under each year. Six positions therefore have an identical normalized caption, year and signed amount to another position. Swapping the source evidence between them corrupts the printed address while preserving all three fields. Check label and amount evidence independently. The physical address test does not establish that a downstream system understands the accounting unit or the parent section of each occurrence.

[Preparation](prepare.py) and [verification](verify.py) follow the [earlier reference rules](../instance_fresh/PROTOCOL.md). The original and extracted page must reproduce the same label boxes, values, positions and raster. PyMuPDF and Poppler can share source defects. The 42 directed same-name swaps are distinguishable by baseline. The unique-caption comparison covers 229 amounts. Two builds reproduced the selected PDFs and both reference files byte for byte. [Overlap checks](overlap.json) found zero exact matches by file, normalized page words or grayscale thumbnail across 200 DP-Bench documents, 1,010 ParseBench documents and 233 previous financial samples. These checks compare page slices. Reuse of publisher reports is deliberate.

## Replay

Use the [existing setup](../forensic_final/PROTOCOL.md) from the repository root in a new private directory. Keep source documents, selected pages, references and predictions private. The optional overlap command takes previously prepared PDF directories.

```sh
set -eu
umask 077
F=tools/bench/instance_leaders
sha256sum -c "$F/SOURCE.sha256"
python -B "$F/prepare.py" "$WORK"
python -B "$F/verify.py" "$WORK"
python -B "$F/profile_leaders.py" "$WORK" | cmp - "$F/profile.json"
python -B "$F/overlap.py" "$WORK" "$DP" "$PARSEBENCH" \
  "$FUTURE" "$ISSUERS" "$EXTERNAL" "$BANK" "$TREASURY" "$CANADA" "$RESERVE" \
  "$FINAL" "$REVIEW" "$HOLDOUT" "$PERIOD" "$FISCAL" "$HARD" "$REPEAT" "$CLOSE" \
  "$LOCKED" "$FRESH" "$PAGES" "$REPLICATION" "$PARALLEL" "$FINALFRESH" "$FINALPAGES"
```
