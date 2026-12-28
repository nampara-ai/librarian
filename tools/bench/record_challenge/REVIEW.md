# Exploratory review audit

This diagnostic was designed after observing the locked trial. It examines the emitted records in each table against its review field, then distinguishes warnings on neighboring tables. It excludes expected monetary cells for which no figure was emitted. Document routing and downstream policy are outside the scope of this measurement.

From the same directory as the frozen scripts, run the following after the primary evaluation.

```sh
python -B review_audit.py "$PRIVATE/experiment" "$PRIVATE/corpus" > "$PRIVATE/review_audit.json"
```

The script links projections to the original evidence manifest, checks for overlapping claims between tables, and reconciles emitted totals to the frozen report. It groups findings by review status and design. Each arm gave the same findings.

| Table-level records review | Tables | Exact | Conflicting | Incomplete |
| --- | ---: | ---: | ---: | ---: |
| Warning on this table | 54 | 1,187 | 720 | 222 |
| Warning on a sibling table alone | 6 | 54 | 108 | 54 |
| No table warnings anywhere on that page | 90 | 4,435 | 0 | 0 |

Each sibling-only case comes from the side-by-side design. A downstream process that accepts all tables with an empty review array would miss the 108 conflicts in those six related renderings. A page-level hold for tables sharing context merits prospective testing. The observed 4,435 successes come from related synthetic pages selected after seeing the results. Generalization and the cost of withheld correct records remain open.
