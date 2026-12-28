# U.S. Bureau of Labor Statistics CPI-U transfer

This panel evaluates full signed assignments on public publisher schedules with grouped periods. Prepare and lock all sources, the policy and scorer before opening any reader predictions. Each subsequent run using observations from this panel is a regression run. The evaluation author inspected source documents and HTML alone.

## Source

The [Bureau of Labor Statistics archive](https://www.bls.gov/bls/news-release/cpi.htm) publishes the [PDF](https://www.bls.gov/news.release/archives/cpi_01152025.pdf) and [separate HTML tables](https://www.bls.gov/news.release/archives/cpi_01152025.htm) for each release. The selected releases cover December 2022, December 2023, and March, June, September and December 2024. Take all of Tables 1 and 3, comprising expenditure categories and special aggregates. The manifest lists release dates in MMDDYYYY notation and one-based page numbers. Twelve selected pages contain 486 detail rows with nine positions each. There are 4,368 printed values, including 757 negative changes and 150 zeros. Six positions have no reported number. These measures include relative importance, index levels and percent changes. They do not represent dollar transfers.

Selection used the public source alone. A previous exploratory download of CPI for May 15, 2024 exists in the broader workspace. That date lies outside this panel. The same publisher templates recur. Several 2024 releases share observations. Interpret the study as two related layouts from one publisher and six dates. Its results do not establish generalization across publishers, scans or transaction ledgers.

Each release supplies a PDF digest and two digests of the companion HTML table content. Pages are copied losslessly, given opaque sequential names and checked for identical rendering in MuPDF. HTML row labels, parent headings, terminal periods and all signed decimal strings form the answer key. The preparer validates each visible row label and amount against MuPDF text sorted in physical order, checks the dates by printed position and the header character inventory, and checks the entire signed amount sequence with Poppler. Parent group spans follow the HTML. The amount boxes in the key originate from the PDF. SHA-256 over the compact, sorted JSON key is 254e54b1b4375c4d1b7ea9c66b737a4d28c95a66fa7295eddcbc1b57cb6e233f. Keep source files, keys, layouts and per-document predictions private.

## Endpoints

The primary exact count requires one signed decimal under the unique row and complete ordered heading on the corresponding single page. Divide by 4,368. Concatenate levels in order, fold case and remove punctuation and whitespace. The stub normalization also removes trailing numerical footnote markers. All normalized reference keys must be unique. The four outcomes exact, wrong, multiple and unassigned partition the target set. A claim at a blank or outside the expected keys receives separate accounting. Always retain emitted counts, negative_exact, negative, missing and duplicated locations. Paired transitions compare each arm to the first arm's key outcomes.

The additional strict_exact count requires the amount references to point to the same physical cell, cover all its printed words, reproduce the exact spelling including signs and grouping punctuation, and have one unique claim on those digits. For physical localization, use the set of digit-bearing word centers inside each MuPDF amount box extended by one point. A claim with a unique exact core can be checked for polarity even when its heading is absent. Count targets with a nonzero opposite claim once as physical_wrong_polarity. Report unlocated_claims, unmapped_targets, physical_omitted, physical_duplicate and physical_omitted_negative alongside this count. A zero reading at a negative target contributes to value error, not polarity. The physical_wrong_owner count includes incomplete labels and headings. The counters physical_exact_value and physical_exact score the signed value at the correct coordinates without requiring ownership, respectively without and with spelling and word evidence. Neither measure establishes that the correct header or row text itself has an authentic word reference.

## Replay

Use Python 3.12 with PyMuPDF 1.26.6, lxml 6.1.1, blake3 1.0.12, Poppler pdftotext 25.03 and curl. Set WORK, LIBRARY and LAYOUT to private locations. Launch from repository root. Supply one report under each PDF stem for each arm using the common statement projection.

```sh
umask 077
T=tools/bench/forensic_external
sha256sum -c "$T/SOURCE.sha256"
python -B "$T/prepare.py" "$WORK"
python -B "$T/check_score.py" "$WORK"
"$EXE" --library "$LIBRARY" parse "$WORK/pdfs" --plain --words --furniture --jobs 2 \
  --pdfium "$PDFIUM" --create-output -o "$LAYOUT" --json
python -B "$T/score.py" "$WORK" --arm previous "$LAYOUT" "$BASE" --arm candidate "$LAYOUT" "$TEST"
```

The optional overlap screen accepts the slice folder followed by the DP-Bench, ParseBench, Federal Reserve archive, Treasury archive, Canadian test slices and prior CPI PDF locations. It measures exact byte, token and small grayscale page matches. It cannot rule out revised or transformed copies. check_score.py tests all reference assignments, then challenges sign inversion, incorrect headings, swapped references and duplicate claims.
