# Paired ledger pilot

This control isolates changes in the printed layout, signed numbers, units and periods of one invented ledger. The generator and scorer were fixed before the evaluator saw any parser results. Seed 71247061 fixes document names and data. The 12 layouts cross four related contents for 48 single-page native PDFs. Each has 10 accounts and four numeric columns, with 37 occupied slots and three deliberate blanks. Across all renderings there are 1,776 amounts and 144 blanks.

The layouts vary fonts, spacing, ruling, bands, interrupted dividers, merged header cells and line wrapping. Each layout contains the same original ledger, a second draw of amounts, the original with period columns exchanged together with their amounts, and the original with EUR replacing USD. The unit switch tests label propagation and preserves printed values. This is one generator and one financial schema. The 48 files do not represent 48 independent samples of business documents.

## Reproduce

Use Python 3.12 and ReportLab 4.4.10. Set WORK to a fresh private folder outside the checkout. Keep the generated PDFs, truth and parser outputs there. The scorer checks the fixed inventory digest and the SHA-256 of every input. Three local generations produced identical inventories.

```sh
python3 ledger_pilot.py generate "$WORK/pilot"
sha256sum "$WORK/pilot/truth.json"
```

Expected inventory hash is `8578c6a3a57bcf3bbc9d2c3b7a899d707adcaa74352cb0673c50e1444429aab0`. Parse the entire `$WORK/pilot/pdfs` directory in each build with the same options and `--words`. Keep output directories separate. Use the layout directory of each run.

```sh
python3 ledger_pilot.py score "$WORK/pilot" "$WORK/before" > "$WORK/base.json"
python3 ledger_pilot.py score "$WORK/pilot" "$WORK/after" --versus "$WORK/before" > "$WORK/paired.json"
```

The output contains totals under `all`, one row per layout and one per content variant. Each breakdown covers the same files. Missing counter keys mean zero.

## Score contract

A correct amount requires one table, a unique matching account in column zero, a unique complete heading path covering sector, currency and year, a single numeric cell at their intersection, the exact signed decimal value, and word centers within the expected printed box. Whitespace and case in labels are ignored. Spanning headers contribute to each covered column. The heading path concatenates nonempty cells above the first matched account. Explicit header flags are optional. An extra caption or a fragmented stub can therefore cost many matches at once.

* `amount_at_source` counts occupied boxes with the exact value and source word positions in any table cell, independently of account and heading. It diagnoses whether grouped interpretation lost an otherwise intact value.
* `correct`, `wrong_value`, `unverified_position` and `misses` partition occupied targets. A missing layout, multiple tables, absent unique key or unparseable value counts toward misses. A wrong value requires a resolved numeric intersection. The scorer does not use warning states or classify these as silent errors.
* `exact_table` requires complete record coverage in expected row and column order with explicit blank cells, four value columns and no extra body rows. It accepts equivalent flattened and spanning header representations.
* `restored`, `retained` and `lost` compare identical occupied slots. Per-file wins, ties and losses use the count of correct slots. Files can tie while changing which records are correct.

Before scoring, a separate PyMuPDF 1.26.6 extraction checked every printed heading path, row label, amount and blank against the generated reference at known coordinates. Ideal cell mappings passed the scorer. Deliberate amount and source-word substitutions produced the expected distinct error categories. The check measures ordinary layout exports and an independent lookup convention. Product-specific record projections, scan quality and general deployment accuracy require separate evidence.
