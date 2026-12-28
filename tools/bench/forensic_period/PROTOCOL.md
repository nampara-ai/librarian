# Regional time series and income components

Freeze this evaluation and the candidate readers before inspecting any predictions. The source author prepared the panel independently using the published PDFs, workbooks and previous evaluation contracts. The source author did not inspect the holdout results.

## Selection and scope

Source is the U.S. Bureau of Economic Analysis, Gross Domestic Product by State and Personal Income by State. For example, see the [first quarter 2025 PDF](https://www.bea.gov/sites/default/files/2025-06/stgdppi1q25.pdf) and [workbook](https://www.bea.gov/sites/default/files/2025-06/stgdppi1q25.xlsx). Use Tables 3 and 4 in the first three quarterly releases of 2024 and first quarter release of 2025. These four PDF and Excel pairs share the current 15-column time series and 12-column component designs. Older releases considered during preparation have a different period structure. Requests for the fourth quarter 2024 and second quarter 2025 pairs did not obtain usable pairs at the selected URLs. See the precise retrieval paths in period.py and the pinned raw digests, pages and table numbers in sources.json.

Take every row on both selected pages, from United States to Washington. All eight contain 60 geography labels. Table 3 has two annual dollar levels, five quarterly levels, year and quarter change rates and two ranks. Ten geography rows have both ranks unavailable on each page. Table 4 has percent changes, a repeated personal income rate under its own heading, three contributions in percentage points and four dollar changes. Repeated observations come from a common publisher. This panel measures a different publication family from the earlier BEA monthly study. It represents four releases and two layouts. A high count of related numerical targets cannot establish broad transfer.

## Independent reference

Across eight pages there are 6,480 slots. The periods family contains 3,520 reported values, 31 negatives, three zeros and 80 unavailable rank slots. The components family contains 2,880 values, 195 negatives and four zeros. The combined denominator is 6,400 reported figures including 226 negatives and seven zeros. These measures include percentages, dollar levels and ranks.

The preparer reads workbook labels, header groups, periods and numeric values. It checks every signed decimal against the ordered MuPDF amount sequence with a row and column alignment bound. It also requires a matching complete line with each label and all its displayed values in the independent Poppler extraction. It copies each selected page and verifies identical MuPDF rendering. The frozen key contains PDF word boxes and printed spellings, document hashes, Excel headings and labels. SHA-256 of the compact sorted key is c4b1ce58a2a7f9b29048b7a171b36684c23e48dd3d3ba52c339f3327ff0a3710.

## Scoring

Each key requires its geography, ordered heading text including the parent measure and any year and quarter, and signed decimal. Concatenate levels in order, fold case, remove punctuation and spaces, and ignore identified numerical footnote suffixes and terminal or pre-quarter revision and preliminary markers on dates. Preserve all other substantive levels, including the annual rate qualifier on quarterly dollar levels. Per-page keys must be unique. Count exact, wrong, multiple and unassigned over every target. Keep outside-key emissions, negative coverage and claims in missing slots visible. A repetition under the wrong date or measure receives no exact credit.

The [common physical checks](../forensic_external/PROTOCOL.md) require exact printed spelling and unique digit support at the correct physical address for strict_exact. Check physical_wrong_polarity even when the row or heading is wrong. Report unlocated_claims, unmapped_targets, physical_omitted, physical_omitted_negative and physical_duplicate for interpreting the polarity diagnostic. Paired transitions use the first arm as baseline. Oracle tests include all signed targets, opposite polarity, dropped parent headings, a fabricated rank at a missing location, duplicate claims and swapped source evidence.

## Replay

Use Python 3.12, openpyxl 3.1.5, PyMuPDF 1.26.6, blake3 1.0.12, lxml 6.1.1, Poppler pdftotext 25.03 and curl. Start from the repository root under private fresh directories. Read each native layout with all candidate projectors, retaining separate outputs by stem. Keep original releases, labels and individual predictions private.

```sh
umask 077
T=tools/bench/forensic_period
sha256sum -c "$T/SOURCE.sha256"
python -B "$T/period.py" "$WORK"
python -B "$T/check_score.py" "$WORK"
"$EXE" --library "$LIBRARY" parse "$WORK/pdfs" --plain --words --furniture --jobs 2 \
  --pdfium "$PDFIUM" --create-output -o "$LAYOUT" --json
python -B "$T/score.py" "$WORK" --arm previous "$LAYOUT" "$BASE" --arm candidate "$LAYOUT" "$TEST"
```

The optional overlap check accepts the regional slice folder followed by DP-Bench, ParseBench, Federal Reserve archive, Treasury archive, Canadian page folder, earlier BEA GDP PDF, BLS slice folder and BEA monthly slice folder. Exact hashes cannot identify all revised or transformed copies.
