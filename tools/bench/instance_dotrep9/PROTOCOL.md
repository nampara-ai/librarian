# Additional blind transfer for dotted statements

The source preparer remained blind to reader output throughout both panels. This panel combines the C&F Financial statement reserved during the [first acquisition audit](../instance_dots9/acquisition.json), index 101, with three issuers identified in the [next search](acquisition.json). The [manifest](inputs.json) includes URLs, selected physical pages, source hashes, row bands, joins, cuts and both answer digests. The primary target is each signed printed amount with its own account anchor and year. Track erroneous assignments to dashes separately.

| ID | Issuer | Page | Fiscal years | Rows | Signed | Negative | Dashes |
|---|---|---:|---|---:|---:|---:|---:|
| g005 | C&F Financial | 93 | 2025 to 2023 | 47 | 133 | 62 | 8 |
| g006 | Broadridge Financial Solutions | 81 | 2024 to 2022 | 35 | 102 | 48 | 3 |
| g007 | American Water Works | 114 | 2024 to 2022 | 36 | 97 | 42 | 11 |
| g008 | Cable & Wireless Communications | 49 | 2024 and 2023 | 14 | 27 | 13 | 1 |
| Total | | | | 132 | 359 | 165 | 23 |

The additional search covered Q4-hosted annual reports. I removed previously attempted publisher IDs and used the same first cash flow page scope as the [five-issuer study](../instance_dots9/PROTOCOL.md). Of 90 additional URLs, 17 returned HTTP errors and 19 exceeded 7.8 MB. The candidate log records pages containing a cash flow statement title in the first 520 layout characters, the year 2023 with either adjacent year, and six or more runs of at least six dots after spaces are removed. Cable & Wireless page 41 refers to the statement in a capital expenditure reconciliation. Its consolidated cash flow statement starts on page 49. Its two periods test transfer across table widths. This convenience sample has limited coverage of report families.

[Source checks](verification.json) confirm 45 exact identities. Broadridge discloses rounding on this page. Component sums less the stated total equal negative 0.1 million in four more checks, covering operating cash in 2022, investing cash in 2024 and 2023, and the ending balance in 2022. Every position retains its printed amount. These discrepancies remain outside the exact count. The reference audit explicitly checks their locations and residuals. The arithmetic check code is isolated from the reader.

C&F and American Water include wrapped captions. American Water prints additional dollar figures and dates inside descriptions. The two-year filing has fourteen separate contiguous dot runs. On the other pages the dots have spaces in native text. The [profile](profile.json) counts 130 rows with at least six dots after spacing normalization, covering 353 signed targets. Numeric evidence excludes 742 directed neighbor assignments including dashes. Rebuilding from cached reports reproduced the reference files and single-page PDFs exactly. [Overlap screening](overlap.json) found zero matching files, word streams or grayscale thumbnails across 200 DP-Bench, 1,010 ParseBench and 241 earlier finance documents using cached signatures supplemented with the latest references. Text-layer mistakes can affect both source extractors.

## Reproduction

Use the [existing environment](../forensic_final/PROTOCOL.md) from the repository root with WORK pointing to a private new directory. Keep downloaded reports and page-level references outside the checkout. The optional overlap check uses the preceding studies' PDF directories.

```sh
set -eu
umask 077
F=tools/bench/instance_dotrep9
sha256sum --quiet -c "$F/SOURCE.sha256"
python -B "$F/prepare.py" "$WORK"
python -B "$F/verify.py" "$WORK" | cmp - "$F/verification.json"
python -B "$F/profile_leaders.py" "$WORK" | cmp - "$F/profile.json"
python -B "$F/overlap.py" "$WORK" "$DP" "$PARSEBENCH" \
  "$FUTURE" "$ISSUERS" "$EXTERNAL" "$BANK" "$TREASURY" "$CANADA" "$RESERVE" \
  "$FINAL" "$REVIEW" "$HOLDOUT" "$PERIOD" "$FISCAL" "$HARD" "$REPEAT" "$CLOSE" \
  "$LOCKED" "$FRESH" "$PAGES" "$REPLICATION" "$PARALLEL" "$FINALFRESH" "$FINALPAGES" \
  "$LEADERS" "$DOTS9" | cmp - "$F/overlap.json"
```
