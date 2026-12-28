# Financial statement ownership at repeated labels

The reference author prepared the source material without access to any reader predictions. This independent convenience sample covers ten annual reports on publisher websites. Searches targeted industrial, energy and financial companies, including the common phrase “other, net”. Prior publisher IDs were screened before download. The [acquisition log](acquisition.json) retains all 13 attempted URLs, including two over the 7.8 MB file limit and one with unreadable native text. The selected page is the first consolidated cash flow page in every readable report. Eight pages contain repeated normalized account labels. Two pages serve as controls. The tests concern selected native pages and do not establish whole-report performance. The cash flow statements of Ally, Jefferies and Ameriprise extend to later pages.

| ID | Issuer | PDF page | Rows | Amounts | Negative | Repeated-label amounts | Dashes |
|---|---|---:|---:|---:|---:|---:|---:|
| r000 | Ally Financial | 133 | 30 | 87 | 37 | 6 | 3 |
| r001 | Jefferies Financial Group | 65 | 36 | 93 | 51 | 12 | 15 |
| r002 | TFS Financial | 82 | 46 | 135 | 53 | 11 | 3 |
| r003 | Flagstar Bank | 77 | 44 | 113 | 42 | 0 | 19 |
| r004 | Ameriprise Financial | 70 | 36 | 108 | 47 | 6 | 0 |
| r005 | Sanmina | 51 | 34 | 96 | 38 | 0 | 6 |
| r006 | Otter Tail | 59 | 32 | 95 | 43 | 6 | 1 |
| r007 | Horace Mann Educators | 80 | 40 | 113 | 53 | 6 | 7 |
| r008 | Tyson Foods | 49 | 39 | 103 | 42 | 9 | 14 |
| r009 | Masco | 49 | 36 | 90 | 50 | 12 | 18 |
| Total | | | 373 | 1,033 | 456 | 68 | 86 |

Masco reports 2024, 2023 and 2022 from left to right. The other nine report 2025, 2024 and 2023. The [manifest](inputs.json) locks each source URL, PDF identity, position, printed year sequence, lane boundaries and explicit joins. Four wrapped descriptions require two-line joins. Every included row has three positions. Keep the page and physical row identity in the scoring key. Count unsupported or unassigned numeric cells against coverage. Check false claims at all 86 printed dashes.

## Evidence

[Preparation](prepare.py) reuses the [earlier independent native key builder](../arb_locked/prepare.py) with its Poppler transcription and lane checks, PyMuPDF word positions and raster equivalence checks. It also produces label_boxes.json, a mapping from ID to label rectangles in the exact row order in truth.json. Each rectangle contains left, top, right and bottom in PDF points measured from the upper left. It encloses all account words, including printed leader dots and both lines of wrapped labels. The preparer finds the physical line group containing the row's value boxes, requires an exact label match and checks that the full source and extracted page have identical caption geometry. Each row must have a unique anchor in source order. The manifest pins the canonical answer and label hashes. Two builds from the cached reports reproduced the same pages, keys and rectangles byte for byte. Shared defects in the underlying text layer remain possible.

A normalized label repeats when it occurs in at least two reference rows on the same page. The repeated subset covers 23 printed rows containing 68 amounts, 39 negatives and one dash. These include names repeated three times and identical descriptions in different financial sections. The earlier [issuer scoring contract](../forensic_issuers/PROTOCOL.md) covers the remaining 965 amounts, 417 negatives and 85 dashes. Its [local wrapper](score.py) is a compatibility check. Use the row-instance scorer for the full panel. [Verification](verify.py) checks every anchor and amount, tallies both subsets and exercises the earlier scorer on injected false claims at dashes, duplicate rows, inverted negatives and ambiguous years.

The [overlap audit](overlap.json) found zero matches in page files, normalized word inventories and grayscale thumbnails against 200 DP-Bench documents, 1,010 ParseBench documents and 196 earlier financial samples, including all 53 prior arbitration company pages. Related page designs and financial conventions can recur across issuers.

## Replay

Use the [earlier setup](../forensic_final/PROTOCOL.md) from the repository root. Keep publisher reports, reference pages, keys and individual predictions in a fresh private work directory outside the repository. The optional overlap command takes the prior input PDF directories.

```sh
set -eu
umask 077
F=tools/bench/instance_fresh
sha256sum -c "$F/SOURCE.sha256"
python -B "$F/prepare.py" "$WORK"
python -B "$F/verify.py" "$WORK"
python -B "$F/overlap.py" "$WORK" "$DP" "$PARSEBENCH" \
  "$FUTURE" "$ISSUERS" "$EXTERNAL" "$BANK" "$TREASURY" "$CANADA" "$RESERVE" \
  "$FINAL" "$REVIEW" "$HOLDOUT" "$PERIOD" "$FISCAL" "$HARD" "$REPEAT" "$CLOSE" "$LOCKED"
```
