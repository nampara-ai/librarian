# FB-03. A marked expense and a disputed period

[Selector](../../../tools/bench/forensic_recovery11/heading.py) · [Census replay](heading.json) · [Generated native controls](heading-generated.json)

The [earlier census](../receipts/composed.json) had 486 correct values in 504 positions on both paths. A printed negative amount included its footnote symbol in the same PDF word. The complete row then failed ordinary numeric verification. The new guarded path recovered all three values in that row on both paths. It returned 489/504, with zero wrong years or values, 12 held values and three missing. The two paths use the same ten previously examined PDFs.

## Marked words

The ordinary parser continues to require literal sign and digit evidence. The new selector admits a derived verification view for one held row containing an attached footnote after a parenthesized amount. A unique corresponding native note must appear below the grid. Numerical, qualified, conflicting or scale-sensitive notes face additional exclusions. Those tests cannot establish the legal significance of every footnote.

The verification view retains the original word address and removes the exact marker from one token in a private copy. The reader computes a distinct layout digest for this view. The existing account census must independently reconstruct the row using a second complete schedule. All amounts come from their own source page. The selector requires identical prior cells and one added, fully supported account spanning exactly the held words. A changed prior cell, new review problem on the recovered row or lost unrelated ambiguity aborts recovery.

The resulting lookup keeps the original layout reference and retains a footnote_evidence object in table scope. It records the source spelling, numeric substring, suffix, note location, held words, recovered address and both view and projection digests. Recompute the view from the original bound report on import. Literal-only consumers should continue holding marked words until they understand subword evidence. These results concern the experimental lookup and its synthetic controls.

## A counterexample to perfect coverage

An uninterrupted annual schedule in the original controls contains a monetary label followed by three year-shaped figures. The first heading gives 2025, 2024 and 2023. The disputed line gives 2020, 2009 and 1900. Its indentation, spacing and font are consistent with an amount row. A diagnostic interpretation that treats an irregular sequence as monetary completes the original answer key at 504/504 on both paths.

An independently generated freight example tests the ambiguity. The same printed line can indicate Freight expense with amounts of 2015, 2007 and 1991, or an expense breakdown for those three years. Under the second reading the diagnostic releases three spurious amounts and attaches twelve real amounts to incorrect years. That interpretation is a deliberately assigned counterfactual on one synthetic source. It demonstrates the limit of geometric inference. The diagnostic is excluded from default selection.

The default reconstruction requires a printed aggregate. It checks exact column sums across the complete body, including the disputed line, and rejects an independently closing lower schedule. It also requires a monetary account, an explicit scale, a regular original period series, adjacent native rows with complete cells and a physically aligned grid. A lone schedule lacking that evidence remains disputed. A coincidental arithmetic identity or a genuine change in accounting scope remains a possible source of error.

## Additional native controls

The [generator](../../../tools/bench/forensic_recovery11/test_heading.py) varies font sizes, grid widths and placement of the disputed row. The [trial](../../../tools/bench/forensic_recovery11/heading_trial.py) sent 27 generated PDFs comprising 36 pages through the pinned Fast parser, native records engine and research selector. Three complete aggregates and three marked rows supplied 24 targeted amounts. The previous lookup returned zero of those 24. The new lookup returned 24 with matching values and years. All 21 control indices remained identical, including one-unit discrepancies, lower-section-only totals, regular and expressly historical series, missing totals, orphan marks and contradictory unit notes. These controls share a synthetic template. No publisher generalization rate follows. Six additional unit tests exercise the direct PDF word path and malformed evidence.

From repository root, set C to the FB-02 enclosure, N to its prior native run, WORK to an empty private directory, and PARSER, PDFIUM and RECORDS to the pinned executables and library. The prior [study](../receipts/README.md) documents the environment.

```sh
set -eu
umask 077
G=tools/bench/forensic_recovery11
python -B "$G/test_heading.py"
python -B "$G/heading_trial.py" --controls "$C" --native "$N"
python -B "$G/heading_trial.py" --generate "$WORK/generated"
bash tools/bench/forensic_witness/frozen.sh "$WORK/generated" "$WORK/native" "$PARSER" "$PDFIUM" "$RECORDS"
python -B "$G/heading_trial.py" --native "$WORK/native"
```

Compare the counts and source evidence on each run. Native layout hashes can change with paths and timing.
