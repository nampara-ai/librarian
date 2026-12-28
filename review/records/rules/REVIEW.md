# How much protection does a warning buy?

A consumer that reads one table at a time can miss ownership errors on a page. The parser emits a review list for each table. We measured two additional filters as research tools. Page scope routes all figures on a page to review when any table has a review entry. The geometry check also holds individual tables with ambiguous numeric columns, labels or heading positions. The latter reads the ordinary records JSON and has no access to the test answers.

## Method

[Policy freeze](NEIGHBORS.md) · [First prospective input lock](https://github.com/nampara-ai/librarian/commit/c3034eb2bb94ccdea854c47e4b269f31b8a1cd13) · [Geometry policy freeze](https://github.com/nampara-ai/librarian/commit/483d4b077ad8ac13598b2b5ff084053e0f1529b0) · [Independent expense schedules](https://github.com/nampara-ai/librarian/commit/d61e7303f002c0c9d590676b5d53cf938b435c5e) · [Period heading stress lock](https://github.com/nampara-ai/librarian/commit/93ec9f62861d2d399ee72e4d9a41341c68a5c25b)

A correct figure needs the original printed row, the ordered source heading words and the signed magnitude. A missing part of a heading counts as incomplete. A conflicting source row or column owner counts as wrong. Precision is correct figures divided by all figures left outside review, including incomplete claims. Coverage is correct figures outside review divided by every target, including omissions. Both builds produced the same policy counts. Related renderings repeat targets. This analysis simulates a consumer. It does not change records or authorize automatic release.

## Results

Each entry counts correct figures / all figures remaining outside review. Page and geometry columns use progressively wider holds. The last two columns describe residual problems after applying both holds.

| Study | Table review | Page review | With geometry | Wrong owner | Incomplete |
|---|---:|---:|---:|---:|---:|
| [Crossed ledgers](results/review-crossed.json) | 4,489 / 4,651 | 4,435 / 4,435 | 4,435 / 4,435 | 0 | 0 |
| [Neighboring settlements](results/review-neighbors.json) | 852 / 956 | 852 / 956 | 804 / 804 | 0 | 0 |
| [Expense schedules](results/review-schedules.json) | 1,974 / 1,974 | 1,966 / 1,966 | 1,952 / 1,952 | 0 | 0 |
| [Period headings](results/review-periods.json) | 1,028 / 1,260 | 900 / 1,092 | 900 / 1,092 | 0 | 192 |

The [first audit](results/review.json) found six tables carrying 108 ownership conflicts, 54 incomplete figures and 54 correct figures despite empty table-level review lists. Sibling warnings identified those six cases. That result motivated the page proposal.

On [39 new settlement pages](results/neighbors.json), page scope had no incremental effect. Every one of 104 unflagged conflicts occurred on a page with no table warnings. The [audit](results/neighbors-audit.json) and [policy counts](results/neighbors-summary.json) include all 360 omissions separately. The development diagnosis found combined period headings spanning separate columns and a second label column interrupting the amount block. A [geometry check](../../../tools/bench/record_geometry.py) caught the 104 errors and held 48 additional correct figures here. It left 804 of 1,908 targets supported outside review. This is the cohort that informed that check.

On [60 independent expense pages](results/schedules.json), 249 targets had conflicting owners and 103 were omitted. Existing table warnings caught all the conflicts. Page scope held eight more correct figures and geometry held another 14 from single amount columns. [Audit](results/schedules-audit.json) · [Policy counts](results/schedules-summary.json).

On [54 targeted period controls](results/periods.json), 220 targets had conflicting owners, 448 were incomplete and 424 were omitted. Page scope held an extra 128 correct and 40 incomplete figures. Geometry held zero additional figures. Precision was 82.42% and coverage 40.98%. The [audit](results/periods-audit.json) locates the remaining 192 incomplete claims on four parallel designs sharing the smaller gap. In synthetic example 2a33f9cb3132, one printed group title, North Coast, was split into two column names, North and Coast. Both positions appeared plausible and the Q1 and Q2 leaves survived. The full ownership path was lost. This example contains 48 incomplete claims. [Policy counts](results/periods-summary.json).

The [Federal Reserve replay](results/review-reserve.json) held all 214 figures under the existing table policy, including all 201 verified hits. Released precision on that material is undefined. Released coverage is zero.

## Disposition

Keep the geometry detector experimental. The prospective cohorts supplied no additional confirmed ownership conflicts for it to catch, and it missed incomplete headings. The clean development precision did not transfer. A consumer should keep the original page and surface all relevant review evidence alongside the transaction. Empty review arrays alone cannot certify a record. A promising next test would check the printed grouping of multiple words above the column dividers against the independently reconstructed financial heading paths.

## Reproduction

Run the [neighbors](../../../tools/bench/record_neighbors/PROTOCOL.md), [schedules](../../../tools/bench/record_schedules/PROTOCOL.md) and [periods](../../../tools/bench/record_periods/PROTOCOL.md) procedures in separate private directories. Preserve the audit JSON exactly as written. For each experiment execute the following with WORK set to its private run directory. The final command is specific to the earlier [publisher replay](../../../tools/bench/record_reserve/frb_records.md), with SAMPLE pointing to the pinned corpus and RUN to the private output directory. All aggregate policy files include the SHA-256 of the parent report.

```sh
python -B "$BENCH/record_neighbors/compare.py" "$WORK/report.json" "$AUDIT"
python -B "$BENCH/record_review/score.py" "$WORK"
python -B "$BENCH/record_review/publisher.py" "$SAMPLE" "$RUN"
```
