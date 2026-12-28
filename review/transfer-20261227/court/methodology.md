# Fee schedules, independent holdout

The evaluator chose 8 full public PDFs from 18 US state, county and city candidates without seeing Librarian output. The selected PDFs contain 74 pages. The labels cover 93 fee rows in eight contiguous blocks, one target page per document. The blocks were chosen for readable, named rows, explicit individual dollar figures and a mix of layouts. Each block includes every priced row between its endpoints. The selection was purposeful. The sample skews toward English, digitally generated US schedules that were clear in Poppler. Three county court offices share Pennsylvania legal terminology. Two county fee schedules come from Minnesota. Treat the PDFs as clustered examples, with substantial variation by layout, subject matter and amount repetition. Prior exposure in private development data remains unknown.

The evaluator read Poppler 25.03.0 layout text and transcribed the labels and fee strings. A second check matched all 93 pairs to the source text by page coordinates. The freeze predates delivery to the runner. The evaluator also rechecked all target pages against Poppler rasterizations, without changing the freeze or reading any model output. The SHA-256 of truth.json is 5f47f35eed24f620a288dc2f1018e774c3c9d66b9abca2a3940916c568e2ed2c.

The selected field is the literal numeric portion of the target fee, preserving thousands commas, zeroes and decimal places. The matching description is the printed row name with collapsed whitespace. Terminal label separators, leaders, headings, other columns and unit suffixes are excluded. The annotations preserve embedded numerals, source spellings, wrapped labels and parentheticals. In one row an embedded surcharge belongs to the description. There are two titles of three letters, each also present inside longer descriptions. A robust scorer should enforce local attachment and one-to-one matching. Repeated prices can inflate agreement under weak matching. Forty-four of 93 target prices occur once within their own block. Uniformly permuting each block's prices among its intact labels yields 18.08 expected correct pairs by chance, using the sum of squared within-block value counts divided by block size. This is a mathematical reference under that permutation, independent of any parser.

## Selection ledger

IDs use zero-based positions in sources.txt. The original URLs and HTTP outcomes appear in downloads.log.

| ID | Source | Disposition |
| --- | --- | --- |
| f00 | New Jersey Courts | HTTP 403 |
| f01 | Travis County, TX | Page 1, first ten civil components, before subtotal |
| f02 | Dallas County, TX | Repeated short labels under different writ categories |
| f03 | Wisconsin circuit courts | Complex surcharge and fine matrices with multiple candidate price columns |
| f04 | Pike County, PA | HTTP 403 |
| f05 | Tioga County, PA | Page 1, right column, fifteen judgment fees |
| f06 | Perry County, PA | Page 2, eight judgment fees |
| f07 | Mercer County, PA | Broken numeric spacing on text inspection plus overlap with three other PA schedules |
| f08 | Chester County, PA | Page 1, middle column, first sixteen judgments and liens |
| f09 | Cass County, MN | Page 2, thirteen annual liquor and beer charges through the late fee |
| f10 | Fillmore County, MN | HTTP 403 |
| f11 | Minnesota statute | Statutory narrative and allocations |
| f12 | Big Stone County, MN | Page 3, fifteen environmental permits |
| f13 | Mower County, MN | Longer schedule of 34 pages. Preferred smaller downloads for full-document execution |
| f14 | Oregon circuit courts | Page 10, first eight priced rows. Two wrapped descriptions and four zeroes |
| f15 | Palo Alto, CA | Longer schedule of 97 pages |
| f16 | Lake County, FL | Longer schedule of 54 pages |
| f17 | City of San Diego, CA | Page 1, eight animal adoption fees |

## Reproduction

Keep evaluation data outside application paths. In a fresh scratch location run `python3 rehydrate.py OUTPUT_DIR`. The helper uses URL and byte hash pins for each complete PDF. It reconstructs the annotations from coordinates and verifies them against the manual freeze digest before writing. Use Poppler pdftotext 25.03.0 and curl. A changed PDF or differing text layout can block reconstruction. Supply matching frozen PDFs in the output directory's pdfs subdirectory to verify existing files offline.

## Prior exposure check

A case-insensitive, fixed-string search across tracked text at commit 783bb8441bd9be2f95236024b9ec278b1c3c17b8 found zero matching full source URLs, publisher hostnames with leading www removed, or SHA-256 values for these eight PDFs. A separate comparison of the complete PDF Git blob IDs against all tracked objects at the same commit found zero exact copies. Historical commits, private runs, transformed copies and model training exposure remain unverified.
