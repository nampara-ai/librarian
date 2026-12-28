# Dot leaders in additional annual reports

This five-issuer challenge tests the handling of long runs of dots between an account name and its amounts. The reference preparer had no access to predictions. Each company supplies its first consolidated cash flow page. The [source manifest](inputs.json) records the primary URLs, PDF hashes, physical pages, column boundaries, line joins and separate reference hashes. Each signed amount requires its printed account occurrence, fiscal year and physical evidence. Dashes are separate false-claim opportunities.

| ID | Issuer | Page | Fiscal years | Rows | Signed | Negative | Dashes |
|---|---|---:|---|---:|---:|---:|---:|
| g000 | Ashford Hospitality Trust | 91 | 2025 to 2023 | 46 | 123 | 62 | 15 |
| g001 | Wheels Up Experience | 89 | 2025 to 2023 | 21 | 59 | 26 | 4 |
| g002 | The Travelers Companies | 123 | 2025 to 2023 | 40 | 113 | 49 | 7 |
| g003 | Service Properties Trust | 103 | 2025 to 2023 | 46 | 119 | 52 | 19 |
| g004 | Industrial Logistics Properties Trust | 83 | 2024 to 2022 | 28 | 68 | 23 | 16 |
| Total | | | | 181 | 482 | 212 | 61 |

## Sample construction

Searches of issuer reports hosted on Q4 used cash flow, annual report, industry and dot leader terms. I filtered for likely annual filings and removed known publisher IDs from earlier input manifests. The [acquisition log](acquisition.json) covers 113 attempted URLs. The file limit excluded 27 and HTTP errors excluded 10. I examined Poppler layout text for 2023 and either adjacent year with at least six runs of six dots. A second pass allowed spaces between dots. Five available issuers with consolidated statements were selected by source inspection, including one whose investing section ends at a page break. Industrial Logistics page 84 continues the selected statement and falls outside the first-page scope.

The acquisition audit searched the complete downloaded inventory after the five sources had been fixed. The log's candidates field records pages with the years and dot counts above and a cash flow statement title in the first 520 layout characters. That audit also found C&F Financial at download index 101, reserved for a subsequent test. Convenience sampling, common report vendors and shared accounting templates limit issuer independence. Two property trusts have especially similar type and layout.

## Physical checks

Ashford has a wrapped loan cost label. Wheels Up places each of 20 dotted runs on the line below its account. Travelers repeats captions in proceeds and purchases, with opposing signs. Industrial Logistics has multiple derivative settlement captions. The two property trusts use separated periods. Service Properties has a second printed heading for the cash reconciliation. Its three supplemental rows are independently transcribed and retained. These differences are in the source text layer. Native word grouping can differ across PDF engines.

The [profile](profile.json) finds at least six consecutive dots after removing spaces on 178 rows carrying 473 signed amounts. Repeated account names cover 32 signed amounts. The [verification](verification.json) checks 45 exact annual identities, including operating and investing subtotals, and verifies that amount positions exclude 1,056 adjacent-row assignments and 36 same-label assignments, counting dashes. Checks use the full reference. Row indices in the verification script identify printed operands for reference arithmetic and are unavailable to the reader.

PyMuPDF and Poppler must agree on row text and column ownership. Selected pages reproduce the original rendered grayscale images, values, labels and physical boxes. A second build from the cached reports reproduced page bytes and both reference files. The two extractors can share text-layer errors. [Overlap screening](overlap.json) found zero exact matches by PDF file, normalized word stream and grayscale page thumbnail against 200 DP-Bench, 1,010 ParseBench and 236 prior finance files. This used existing aggregate signatures with the latest sliced references added.

## Reproduction

Use the [existing environment](../forensic_final/PROTOCOL.md) from the repository root with WORK pointing to a private new directory. Keep downloaded reports and page-level references outside the checkout. The optional overlap check uses the preceding studies' PDF directories.

```sh
set -eu
umask 077
F=tools/bench/instance_dots9
sha256sum --quiet -c "$F/SOURCE.sha256"
python -B "$F/prepare.py" "$WORK"
python -B "$F/verify.py" "$WORK" | cmp - "$F/verification.json"
python -B "$F/profile_leaders.py" "$WORK" | cmp - "$F/profile.json"
python -B "$F/overlap.py" "$WORK" "$DP" "$PARSEBENCH" \
  "$FUTURE" "$ISSUERS" "$EXTERNAL" "$BANK" "$TREASURY" "$CANADA" "$RESERVE" \
  "$FINAL" "$REVIEW" "$HOLDOUT" "$PERIOD" "$FISCAL" "$HARD" "$REPEAT" "$CLOSE" \
  "$LOCKED" "$FRESH" "$PAGES" "$REPLICATION" "$PARALLEL" "$FINALFRESH" "$FINALPAGES" \
  "$LEADERS" | cmp - "$F/overlap.json"
```
