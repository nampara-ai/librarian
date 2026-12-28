# Financial scale confirmation

The [manifest](inputs.json) registers three additional issuer families and four single-page statements from public annual reports. The preparer selected pages from PDF geometry without consulting reader predictions. All sources were previously downloaded for the [dot screen](../instance_dots9/acquisition.json), entries 103, 61 and 69. This trial measures transfer to new keyed material from that archive. The screen looked for annual statements with three printed years together and a scale either on that line or on the next line. One same-line case uses millions and the other uses thousands. The adjacent-scale cases test a pair of related entities with matching amounts.

| ID | Reporting entity | PDF page | Scope |
| --- | --- | ---: | --- |
| q0 | Columbia Banking System, Inc. and Subsidiaries | 85 | Millions, same line |
| q1 | Benchmark Electronics, Inc. and Subsidiaries | 51 | Thousands, same line |
| q2 | Medical Properties Trust, Inc. and Subsidiaries | 74 | Thousands, next line |
| q3 | MPT Operating Partnership, L.P. and Subsidiaries | 79 | Thousands, next line |

This panel has 174 rows with 479 amounts including 211 negatives, plus 43 dash positions. All 44 numerical row vectors agree across the MPT pair. Four normalized labels differ. Each column is one fiscal year. The first two statements run from 2025 through 2023 and the last two run from 2024 through 2022, descending. The MPT references extend through the supplemental dividends row. The lower cash composition reconciliation contains unlabeled totals and lies outside these fixed reference rectangles. Preserve all reader output on that section for separate review. Source slices retain the complete page. The issuer check reads lines in geometric order because Columbia places its caption later in the native word stream. It selects years in the printed column bands to avoid years in caption text. These fixes to the reference verifier left the locked source cuts, keys and answer fingerprints unchanged.

[Preparation](prepare.py) reuses the [previous panel's](../instance_receipts10/PROTOCOL.md) independent PyMuPDF, raster and Poppler checks. [Verification](verify.py) checks issuer lines, scale placement, row anchors and cash identities before grading. The explicit FX line appears before the printed net change in Benchmark Electronics and after the printed net change in the MPT statements. Each MPT statement has a different name for the payment on physical numeric row 31. Each side supplies a positive lookup and a missing-label control for its counterpart. The paired queries treat labels as printed and require no inference about economic equivalence.

The [lookup launcher](lookup.py) invokes the preceding study's evaluator against this directory's manifest. Grade first decisions separately from replays. Report signed and scoped counts separately, including unavailable metadata. Preserve the original answer and label fingerprints. The [overlap screen](overlap.json) compared 22 prior manifests and used cached previous signatures with supplemental PDF sets. No publisher-ID, URL or source digest overlap appeared in those manifests. No exact file, normalized-page-token or grayscale-thumbnail duplicates appeared in 265 earlier financial inputs, 200 DP files and 1,010 ParseBench files. Related entities, repeated wording and near duplicates remain relevant. This small purposive sample has three families.

Run from a checkout with Python 3.12, PyMuPDF 1.26.6, blake3, curl and Poppler. WORK is a private new destination. Use slice-specific native layout and checked index directories. Repeat the prior overlap command with this directory as F and add the first receipts10 PDF slice directory at the end.

```sh
set -eu
umask 077
F=tools/bench/instance_receiptconfirm
sha256sum -c "$F/SOURCE.sha256"
python -B "$F/prepare.py" "$WORK"
python -B "$F/verify.py" "$WORK" | cmp - "$F/verification.json"
python -B "$F/lookup.py" --root "$WORK" --layouts "$LAYOUTS" --indices "$INDICES"
```
