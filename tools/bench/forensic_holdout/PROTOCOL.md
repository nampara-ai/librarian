# Personal income and outlay schedules

This is an additional prospective transfer study. Freeze the implementations, policy and scorer before inspecting reader results. The preparer had access to the original agency publications, the previous evaluation contracts and synthetic oracle mutations. No predictions were used to select files, pages or endpoints.

## Publisher and scope

Source is the U.S. Bureau of Economic Analysis, Personal Income and Outlays. For example, the [February 2025 PDF](https://www.bea.gov/sites/default/files/2025-03/pi0225.pdf) has a [separately published Excel workbook](https://www.bea.gov/sites/default/files/2025-03/pi0225.xlsx). Use February 2022, February 2023, October 2023, February 2024, October 2024 and February 2025. A request for an October 2022 pair did not produce a usable pair during preparation. A GDP publication from this agency had been explored earlier. Those GDP tables are outside this experiment.

Take both monthly levels and monthly changes. These are Tables 1 and 3 for the first two dates and Tables 1 and 2 thereafter. Retain the entire published page and score every line of the principal statement, printed lines 1 through 43, Personal income through Equals personal saving. Addenda use other measures and are outside the target keys. The pages also print a line identifier again on the far right. This convenience sample contains repeated periods and two related schedules issued by one agency. It tests single-page date ownership in the presence of repeated ordinals and year group headings. Six releases provide eight months each. Four include a year transition within the statement.

The pinned set contains 4,128 level and change figures in billions of dollars at seasonally adjusted annual rates. It includes 375 negatives and 43 zero values. The answer digest is c612a6cdec6cfd0530244509c93b09d40f37e0c6eec98cc9aec31c732590fd99 over the compact sorted JSON key. The manifest lists original PDF and workbook SHA-256 digests as well as physical pages and table numbers. Page extraction preserves the source's MuPDF rendering. The verifier requires agreement between every workbook figure and the signed PDF decimal at that row and column, using MuPDF coordinates and sorted row order. It also checks printed years and ordered month labels against the workbook headers. Poppler independently verifies the sequence of signed values and the presence of each row label. Workbook values establish signed numerical identity. PDF text supplies exact spelling and coordinates.

## Measurement

Primary exact requires a unique signed decimal under the matching row label and printed year plus month, in order. Concatenate heading levels, fold case and ignore punctuation, spaces, a shared seasonally adjusted at annual rates heading and terminal p or r release status. A missing year loses credit. Normalize trailing numerical footnotes in stubs. A leading line number or an explicit numerical prefix that contradicts its unique title loses credit. An absent line number is permissible. No missing title is inferred from line number alone.

Report exact, wrong, multiple and unassigned over all 4,128 keys, along with emitted figures, negative_exact and outside claims. Outside includes additional line numbers or addenda interpreted as values and incorrect keys. It has no general correctness judgment. The [physical endpoint](../forensic_external/PROTOCOL.md) is shared with the BLS transfer. Strict_exact additionally requires unique digit support, exact printed spelling and all original words at the correct position. Separate physical_wrong_polarity, physical_omitted, physical_omitted_negative, unmapped_targets and unlocated_claims. Conditional accuracy among claims alone conceals abstentions. The multiple-arm CLI provides transitions relative to the first arm.

The oracle test includes all published targets and deliberate sign inversion, wrong row number, missing year, swapped word evidence and duplicate claims. The optional overlap screen accepts the new slice folder followed by the DP-Bench, ParseBench, Federal Reserve archive, Treasury archive, Canadian test page folder, prior BEA GDP PDF and BLS slice locations. Exact matches alone cannot rule out transformed or similar layouts.

## Replay

Run from the repository root with Python 3.12, openpyxl 3.1.5, PyMuPDF 1.26.6, blake3 1.0.12, lxml 6.1.1, Poppler pdftotext 25.03 and curl. Work under fresh private directories. Generate each projection from the same native layout files using the common statement format. Keep all source documents, labels, projections and individual receipts private.

```sh
umask 077
T=tools/bench/forensic_holdout
sha256sum -c "$T/SOURCE.sha256"
python -B "$T/bea.py" "$WORK"
python -B "$T/check_score.py" "$WORK"
"$EXE" --library "$LIBRARY" parse "$WORK/pdfs" --plain --words --furniture --jobs 2 \
  --pdfium "$PDFIUM" --create-output -o "$LAYOUT" --json
python -B "$T/score.py" "$WORK" --arm previous "$LAYOUT" "$BASE" --arm candidate "$LAYOUT" "$TEST"
```
