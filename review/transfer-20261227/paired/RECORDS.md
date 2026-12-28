# Projected records on the paired pilot

This follow-up tests the CLI report consumed by users of structured records. The original pilot scorer and the paired input inventory were already frozen. This additional diagnostic was designed after inspecting the records schema and example output. The same script measures both revisions. The sample comprises twelve layouts of one generated financial schema, each with four variants.

## Reproduce

Run each build on the same fixed corpus with word retention enabled. For each build set PROGRAM to that build's executable, LAYOUTS to its separate parse directory with librarian-parse.jsonl and PILOT to the generated pilot directory. Python 3.10+ suffices.

```sh
python3 score_records.py "$PILOT" "$PROGRAM" "$LAYOUTS"
python3 score_records.py "$PILOT" "$PROGRAM" "$LAYOUTS" --check-bands
python3 check_records.py "$PILOT" "$PROGRAM" "$LAYOUTS"
```

The program checks the fixed inventory and input PDF digests, passes the receipt layout hash to the records CLI, verifies source digest consistency between receipt, layout and report, and returns aggregate JSON. A missing counter key represents zero. A missing receipt, failed CLI invocation or mismatched artifact stops the run.

The unit is one printed, occupied amount box. Source word centers from every contributing figure part must place the figure in exactly one box. A second figure attributed to the same box invalidates it. Decimal comparison uses exact cents, including zero and negative signs. Account text comes from the proposed label column. Its source word centers must fall in the stub at the correct height. Individual sector, currency and period diagnostics measure presence of the target token. Complete recovery requires the exact ordered path, linked header addresses, the expected source words at their printed header positions, the correct data role, label and exact signed amount. The test derives header bands from the generator's fixed geometry, including the parent over each pair of grouped years. A blank counts as preserved when no figure occupies its printed box. This does not demand an explicit empty cell.

## Findings

The two revisions produced identical aggregate files per mode. All 1,776 occupied targets each had one unique source, the correct signed decimal, account and period, including all 480 negative entries. All 144 blanks were free of figures. The sector matched in 1,701 entries and the currency in 1,703. Complete associations passed for 1,628 of 1,776 targets, including 407 of 444 in each variant. The four columnar files accounted for all 148 incomplete associations. The parser split the shared title across adjacent year columns. One year lost the currency, the other lost the sector.

Each incomplete table carried both duplicate_header_path and header_crosses_body. Sixteen complete tables carried inferred_group. These are table-level flags. The optional band comparison supplied 148 same-address links in four files and reported band_unavailable in 44. The check left all projections unchanged. A second comparison of the raw reports found no differences between builds after ignoring the layout hash.

The sensitivity check starts with a complete projection and tests seven deliberate changes in memory. They cover an incorrect decimal, exchanged source words for equal amounts, missing label, wrong header pointer, incorrect sector and currency, duplicate figure and dropped figure. Both builds passed all checks.
