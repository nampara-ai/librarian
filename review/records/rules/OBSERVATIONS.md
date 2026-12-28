# Experimental measurement reader

This is a separate, read-only experiment under tools/bench. It leaves the shipped parser, records format and monetary checks unchanged. Keep the export local. Its contents identify source documents, account labels and values.

The first two Federal Reserve arms exposed a large gap between the presence of typeset numeric strings and the number of supported financial figures. That observation motivated this experiment. Treat all results on that publisher as exploratory for this reader. The PDF experiment remains frozen. The new reader was fixed at SHA-256 25ba4b4928c7e143713fb17eda6b4b1da6c95e9ad9d4a651d93494d637a33e0e before exposure to the independent measurement controls.

Run the tests, generate one private records report with the layout hash from its successful parse receipt, inspect a directory of reports and optionally produce a separate measurement export. Use a private directory and unique filenames.

```bash
umask 077
python -B "$BENCH/test_record_observations.py"
"$AFTER" records "$LAYOUT" --expect-layout "$HASH" > document.records.json
python -B "$BENCH/record_inventory.py" ./*.records.json
python -B "$BENCH/record_observations.py" document.records.json > document.observations.json
```

The inventory counts short numeric-looking cells in rows outside the header. Identifiers, dates and rates can pass this lexical test. Each cell receives the first applicable status. These statuses describe observed conditions, and several blockers can coexist. A missing leading label includes a label located after another cell. A displayed tenth in a supported column may encounter several other guards. This inventory uses all matching cells, so its denominator differs from the number of unique publisher facts.

The reader requires a repeated numeric column with at least one printed fractional value. Each source row needs an alphabetic label, optionally following a consecutive printed ordinal. All participating rows must agree on the label position. Labels and column paths must be unique within a table. Paths require direct printed anchors. Each extracted token must occupy one ordinary cell with an unambiguous sign. Explicit symbols and ambiguous grouping can trigger abstentions. The result preserves printed precision, the literal token, its address and the source header cells. It assumes decimal points and standard comma grouping. It performs no conversion of units and supplies no authority to infer that a figure is monetary. Header text remains essential for interpretation. Dates, mixed locales, identifiers and unit shifts warrant human review.

To check the incremental value on the Federal Reserve experiment, pass truth.json from the prepared Federal Reserve directory and the directory of per-page records reports for a single arm.

```bash
PYTHONPATH="$BENCH" python -B "$BENCH/record_series_audit.py" "$WORK/truth.json" "$ARM"
```

This comparison appends a separate observation in memory at an unclaimed source address. It preserves existing claims and counts disagreements. The original publisher comparison runs on each view. Its strict targets require a unique normalized row label and the entire header path. A claim outside those keys can escape the wrong-value count. Use the additional claim count and the additional exact matches together. Each run requires all expected reports.
