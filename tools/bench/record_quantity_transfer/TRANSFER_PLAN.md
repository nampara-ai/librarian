# Signed measurement transfer across HTML and native PDF

This protocol freezes the sample, interpretation, test programs, product hashes and receiver-side verification before any candidate output is available. A successful run reports all eight files. Test data, answer keys and raw parse artifacts stay outside the repository.

## Source and sampling

The case registry has Git blob API URLs and SHA-256 for each original CSV. Fetch the blob and decode its base64 content to the corresponding file in the source directory. Preserve all source bytes before digest checks. The sample is fixed in upstream order. No source table is modified in response to an output.

* airports.csv is the first 32 rows of the Vega airport file at https://github.com/vega/vega-datasets/blob/main/data/airports.csv. The first column, iata, is the literal row identifier. The airport name and other descriptors remain separate fields. Latitude and longitude are signed quantities. This slice contains 32 negative longitudes.
* mtcars.csv includes all 32 rows of https://github.com/vincentarelbundock/Rdatasets/blob/master/csv/datasets/mtcars.csv. Engine type and transmission type are encoded as zero or one in vs and am. Both are negative controls for quantity extraction. The other nine fields following the name are measurements or counts. The source dictionary is https://github.com/vincentarelbundock/Rdatasets/blob/master/doc/datasets/mtcars.html.
* swiss.csv includes all 47 rows of https://github.com/vincentarelbundock/Rdatasets/blob/master/csv/datasets/swiss.csv. The district name identifies a row. All six remaining fields contain reported quantities.
* A generated route register has 12 named rows with permit identifiers, years, route codes, malformed readings and status fields. The abstention target is zero linked quantities.

Render every field in lexical form. Keep all headings and the native column order. One source contains repeated interior spaces in a location description. Compare literal raw cell text as an auxiliary count including that field. The reference for linked values requires the original literal row identifier and heading. Each format has 634 positive cells and 394 controls, including headers and stubs.

HTML is a single UTF-8 table with a heading row. The PDF is a single native page with standard Courier, a bold heading row, vector grid lines, left-aligned text and right-aligned numerals. These are generated representations of public data and one synthetic register. The format pair reuses the same rows. This test does not estimate accuracy for scan recognition, fragmented legends, arbitrary layouts or independent samples of PDF authors.

## Protocol

Sort generated file stems lexically. Require exact SHA-256 agreement with the source files, HTML/PDF registry, ground truth, binary, PDFium and observations program. Use an empty library and one job. Require a first-attempt successful parse of every file, no word duplication or loss and matching BLAKE3 source and layout digests. Pass each trusted layout digest to records. Save all records SHA-256 values before running the observations program. Each experiment must echo the source and layout digests. Check original report bytes again after export. Any execution or integrity failure stops the run. Parse notes, if present, remain flagged. Preserve all completed cases without trimming.

Evaluate ordinary records figures, the observations export, and a separate conservative combination. Ordinary figures use their actual amount column, linked row label and complete heading path. Retain every primary figure in the combination. Reserve every existing figure anchor and part in the physical row, including unlinked figures. Add an observation only at a unique unclaimed address with no disagreement with a specified primary label. Separately check the pinned evidence program against the same stored inputs. Verify unchanged records by JSON equality. Compare the complete supplemental observations as multisets including all source fields, sign, path, scale and coordinates. Report agreements, held observations and the count identity for each file. The independent combination remains the scored arm even if the evidence program differs.

Score each format on its own. Match a claim once by document, source element, page one, zero-based row and column, first-column label coordinate, exact label, exact one-entry heading path and equal finite signed Decimal. Equivalent decimal places earn the same numeric credit. No scale multiplier or rounding is applied. Missing labels or paths are unlinked outputs, with no credit. Duplicates count as false positives. Claims on controls are false positives, including categorical codes, regardless of whether their printed numeral is correct. A wrong heading, label or number on an actual quantity incurs a false positive and usually an unmatched quantity. If the expected single table cannot be identified, linked predictions fail the structural test.

Report true positives, false positives by type, unmatched positives, negative-value matches, perfect tables and micro precision, recall and F1. Zero denominators are null. Missing optional event counters mean zero. Preserve the ordinary-only, observations-only and combination counts in each domain. Track additional matches and additional false positives explicitly. The experiment has no threshold search or post-run adjustments.

## Replay

Use Python 3.12 with blake3. Set CLI, PDFIUM, OBSERVATIONS and EVIDENCE to the pinned executable and script paths. Keep the two product scripts adjacent. Set DATA to the directory containing the three downloaded CSV files. Set WORK to an empty scratch directory.

    sha256sum -c TRANSFER_LOCK.sha256
    python3 -B transfer_cases.py "$DATA" "$WORK/cases"
    python3 -B transfer_eval.py "$WORK/cases" "$WORK/out" "$CLI" "$PDFIUM" "$OBSERVATIONS" TRANSFER_PINS.json
    python3 -B transfer_audit.py "$WORK/out" "$EVIDENCE" TRANSFER_PINS.json

The hashes of all original CSVs and the generated inputs are in TRANSFER_CASES.json. The aggregate and per-case counts are in results.json. The program comparison appears in audit.json.
