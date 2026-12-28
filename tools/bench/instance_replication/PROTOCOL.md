# Independent cash flow replication with label anchors

The reference author selected new publisher IDs, built this key independently and inspected no reader output. Freeze the readers and review policy before scoring. The sources cover healthcare, hotels, restaurants, leisure, manufacturing, technology and advertising. Public searches included annual reports with common cash flow labels. This sample is a convenience test of new issuers. The [acquisition log](acquisition.json) records all 12 requests. Two reports exceeded 7.8 MB and one request returned an HTTP error. The sample includes the first consolidated cash flow page from every retrieved report.

| ID | Issuer | PDF page | Rows | Amounts | Negative | Repeated-label amounts | Dashes |
|---|---|---:|---:|---:|---:|---:|---:|
| t000 | HCA Healthcare | 103 | 32 | 96 | 45 | 9 | 0 |
| t001 | Elevance Health | 74 | 43 | 123 | 60 | 9 | 6 |
| t002 | Pebblebrook Hotel Trust | 66 | 36 | 94 | 48 | 0 | 14 |
| t003 | Texas Roadhouse | 175 | 46 | 124 | 51 | 0 | 14 |
| t004 | Six Flags Entertainment | 51 | 43 | 111 | 49 | 0 | 18 |
| t005 | Donaldson | 47 | 36 | 103 | 50 | 0 | 5 |
| t006 | Cognizant | 56 | 35 | 90 | 44 | 0 | 15 |
| t007 | Johnson Controls International | 54 | 42 | 126 | 65 | 9 | 0 |
| t008 | Omnicom Group | 52 | 29 | 80 | 37 | 6 | 7 |
| Total | | | 342 | 947 | 449 | 33 | 79 |

Elevance Health reports 2024, 2023 and 2022. The other eight statements report 2025, 2024 and 2023. Texas Roadhouse uses three distinct December closing dates. Wrapped descriptions can have printed amounts on the first or the second baseline. Several statements have dotted leaders. The [manifest](inputs.json) fixes the URL, file hash, page number, row bounds, year lanes and three explicit two-line joins from the sources.

## Reference and controls

[Preparation](prepare.py) binds the [previous builder](../instance_fresh/prepare.py) to the new manifest. Each report and isolated page must pass the same Poppler and PyMuPDF reference checks. The label_boxes.json sidecar contains the rectangle enclosing the account words, in truth.json row order. Both canonical digests are in the manifest. Values of null represent dashes. Count every signed amount including the 33 under repeated normalized account names, grade each claim against the correct printed label and year, and monitor all 79 dash positions. The repeated subset contains 11 rows, including 19 negative values. Three reports have three occurrences of the same label. Source rows are correlated and the two transcription engines can share errors in native text. This panel tests selected native pages.

[Verification](verify.py) checks signed physical evidence, label text, positions and reused rows. For each repeated label, it also tests whether any amount falls on the baseline of a different occurrence. The 60 directed same-label substitutions must all be physically distinguishable. The [previous comparison](score.py) covers 914 amounts with unique captions including 430 negatives and 79 dashes. The row-instance contract includes all 947 amounts. Independent preparation from cached files reproduced page slices and both answer files byte for byte.

[Overlap checks](overlap.json) cover 200 DP-Bench files, 1,010 ParseBench files and 210 earlier finance files including both the first instance panel and the multi-page samples. The checks compare file bytes, normalized page words and grayscale thumbnails. There were no exact matches. Related templates can still occur.

## Replay

Use the [existing setup](../forensic_final/PROTOCOL.md) from the repository root. Keep the source files, slices, references and predictions outside the repository. The optional overlap audit uses the prior PDF directories. Run the primary scorer separately with the frozen row-instance policy.

```sh
set -eu
umask 077
F=tools/bench/instance_replication
sha256sum -c "$F/SOURCE.sha256"
python -B "$F/prepare.py" "$WORK"
python -B "$F/verify.py" "$WORK"
python -B "$F/overlap.py" "$WORK" "$DP" "$PARSEBENCH" \
  "$FUTURE" "$ISSUERS" "$EXTERNAL" "$BANK" "$TREASURY" "$CANADA" "$RESERVE" \
  "$FINAL" "$REVIEW" "$HOLDOUT" "$PERIOD" "$FISCAL" "$HARD" "$REPEAT" "$CLOSE" \
  "$LOCKED" "$FRESH" "$PAGES"
```
