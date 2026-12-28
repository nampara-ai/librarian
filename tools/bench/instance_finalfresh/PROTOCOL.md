# Additional issuers after the replication round

The reference author sampled ten previously unused publisher IDs from annual report searches without access to predictions. Four attempts failed, including three over the 7.8 MB source size limit and one HTTP error. The [acquisition log](acquisition.json) preserves all attempts. The sample includes the first consolidated cash flow page of every retrieved report. Each selected page has unique normalized captions. This small convenience panel measures transfer and false changes on ordinary accounts. Testing repeated captions requires the [earlier](../instance_fresh/PROTOCOL.md) and [replication](../instance_replication/PROTOCOL.md) panels.

| ID | Issuer | PDF page | Rows | Amounts | Negatives | Dashes |
|---|---|---:|---:|---:|---:|---:|
| z000 | Healthcare Services Group | 40 | 36 | 99 | 41 | 9 |
| z001 | Cardinal Health | 55 | 32 | 91 | 39 | 5 |
| z002 | VICI Properties Inc. | 85 | 27 | 68 | 35 | 13 |
| z003 | Knowles | 53 | 48 | 117 | 52 | 27 |
| z004 | Target Hospitality | 83 | 56 | 131 | 59 | 37 |
| z005 | Xenia Hotels & Resorts | 93 | 42 | 99 | 50 | 27 |
| Total | | | 241 | 605 | 276 | 118 |

All selected statements present 2025, 2024 and 2023 in that order. VICI has three wrapped captions and a continuation on a later page. Its separate limited partnership statement falls outside the study. The [manifest](inputs.json) fixes source URLs, hashes, page numbers, year sequences, column cuts, physical bounds and joins. Score all 605 amounts by signed value and supported account instance and year. Report claims in the 118 dash positions separately. Generalization to full reports, new languages and scans needs other samples.

## Reference

[Preparation](prepare.py) uses the [previous reference builder](../instance_fresh/prepare.py). Poppler and PyMuPDF must agree on the account and values. Recheck the amount locations against the same printed lanes. Each selected page must reproduce the full source on the printed reference, label coordinates and grayscale rendering. Each rectangle in label_boxes.json covers the caption words in truth.json row order, using PDF points from the upper left. Independent replay from the cached publisher files reproduced all page bytes, signed keys and label boxes. Shared native text errors can affect both transcriptions.

[Verification](verify.py) compares the caption text, baseline, digit evidence and native amounts, then exercises dash claims, duplicates, negative sign removal and ambiguous years. Moving each numeric and dash position to an adjacent caption in each available direction yields 1,410 incorrect neighbor assignments. All must be distinguishable by baseline. [Overlap screening](overlap.json) found zero exact matches by page file, normalized words or grayscale thumbnail against 200 DP-Bench files, 1,010 ParseBench files and 223 earlier financial samples including both previous instance panels and both earlier continuation studies. Templates can recur.

## Replay

Use the [earlier setup](../forensic_final/PROTOCOL.md) with a new private directory. Run from the repository root. Keep the source reports, selected pages, reference files and projections outside the repository. The optional overlap command takes the previous input PDF folders.

```sh
set -eu
umask 077
F=tools/bench/instance_finalfresh
sha256sum -c "$F/SOURCE.sha256"
python -B "$F/prepare.py" "$WORK"
python -B "$F/verify.py" "$WORK"
python -B "$F/overlap.py" "$WORK" "$DP" "$PARSEBENCH" \
  "$FUTURE" "$ISSUERS" "$EXTERNAL" "$BANK" "$TREASURY" "$CANADA" "$RESERVE" \
  "$FINAL" "$REVIEW" "$HOLDOUT" "$PERIOD" "$FISCAL" "$HARD" "$REPEAT" "$CLOSE" \
  "$LOCKED" "$FRESH" "$PAGES" "$REPLICATION" "$PARALLEL"
```
