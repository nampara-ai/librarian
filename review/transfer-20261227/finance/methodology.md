# Independent annual statements cohort

The evaluator chose 8 public reports from 17 nonprofit, bank and credit union candidates without seeing Librarian output. The unmodified PDFs span 142 pages. Eight pages received row annotations, each for one contiguous block of 8 to 12 named rows. The evaluator selected first visible occurrences in those blocks and recorded the two adjacent time periods in print order. There are 84 rows and 168 target values, including 17 parenthesized negatives. Seven PDFs contain selectable text. One has an image-only financial statement.

This purposeful English-language sample emphasizes two-column statements with both values present. The sample includes multiple charities and credit unions, numeric references inside descriptions, adjacent statements, labels that recur elsewhere and multiline parentheticals. Two rows carry the same value for both years. All selected display columns put the newer year on the left. A scorer should check both explicit headers, both attached values and the sign. The two equal-value rows cannot detect swapped years. One repeated row on r13 has the same values in two statements. A pure text match cannot distinguish those two occurrences. Treat document families as clusters. Separate the image-only score, reporting its effect on the full sample too. These findings can inform subsequent tests on issuer types, column order, units and languages outside this sample.

The evaluator transcribed the source text or scan directly and checked all target pages against Poppler rasterizations. Amount strings retain thousands separators and accounting parentheses. Currency symbols on target values are omitted. Labels retain punctuation, numbers, note references and literal source spellings, with line breaks joined by spaces. All 74 selectable rows matched a separate coordinate-based Poppler text check. Each of the two manually read ten-row image columns sums exactly to the corresponding printed subtotal. The manual freeze preceded delivery to the runner. Its SHA-256 is 1acd50c7f6b5c4900cc39718a2c0d0ef5d332e3f397b299d7a27db110633cffa.

## Source screening

IDs use zero-based positions in sources.txt. The original URLs and HTTP outcomes appear in downloads.log. No SEC-hosted filings were selected.

| ID | Source | Disposition |
| --- | --- | --- |
| r00 | American Red Cross | HTTP 200, failed PDF signature gate |
| r01 | Minneapolis Foundation | Larger 39-page statement overlapping selected US foundation asset schedules |
| r02 | Robin Hood Foundation | Page 6, all eleven asset rows including subtotal |
| r03 | HIAS Foundation | Page 8, ten successive cash-flow rows across operating and investing sections |
| r04 | Lundin Foundation | Image-only, page 5, ten general and administrative expenses |
| r05 | Community Foundation of the North State | Page 5, ten asset rows with multiline label and embedded dollar figures |
| r06 | Save the Children NZ | HTTP 403 |
| r07 | Picatinny Federal Credit Union | Page 2, left statement, eleven loan rows |
| r08 | Volunteering NZ | HTTP 404 |
| r09 | Tearfund NZ | HTTP 404 |
| r10 | First Service Credit Union | HTTP 404 |
| r11 | Texas Security Bank | Exceeded initial 7 MB per-file limit |
| r12 | Fleetwood Bank | Page 8, first twelve asset rows in thousands |
| r13 | Integris Credit Union | Page 2, twelve rows of first complete income table |
| r14 | Khalsa Credit Union | Short sections and unlabeled intermediate totals. Two other Canadian institutions already cover income and expense schedules |
| r15 | Coastal Community Credit Union | HTTP 404 |
| r16 | Oshawa Community Credit Union | Page 3, all eight expense rows before subtotal |

## Reproduction

Use `python3 rehydrate.py DIRECTORY` in local scratch space outside the application. The helper fetches and hash-checks the complete originals. Poppler 25.03.0 provides pdftotext and pdftoppm. The first run renders expense-block.png from r04 and stops for independent manual transcription. Create a local JSON array of ten rows, each a three-string array of label, left value and right value, in image order. Keep commas and original capitalization. Run `python3 rehydrate.py DIRECTORY --scan LOCAL.json` to check the full digest and write verified truth. Local validation uses the private scan.json from the initial manual reading. Keep all raw answers, generated text, rendered images and originals outside the repository. Future altered source files and different Poppler layout spacing can block regeneration.

## Prior exposure check

A case-insensitive, fixed-string search across tracked text at commit 783bb8441bd9be2f95236024b9ec278b1c3c17b8 found zero matching full source URLs, publisher hostnames with leading www removed, or SHA-256 values for these eight PDFs. A separate comparison of the complete PDF Git blob IDs against all tracked objects at the same commit found zero exact copies. Historical commits, private runs, transformed copies and model training exposure remain unverified.
