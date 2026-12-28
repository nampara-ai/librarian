# Font diagnostic spot checks

These development checks use the public ParseBench 2 financial split described in DEV.md. The [dataset card](https://huggingface.co/datasets/llamaindex/ParseBench-2) names Apache 2.0 as the dataset license. The reference data here consists of independently transcribed development measurements and page coordinates. No official test annotations were downloaded. Keep source documents, renderings, extracted text, layouts and detailed diagnostic logs outside Git. Share the scripts, measurement references, source manifests, aggregate counts and notes. All examples are now development cases.

## Tabular digits

The source documents are single pages from the same Scotiabank third quarter report. The four pages are related, with 16 manually selected readings on each page. I transcribed the printed values from Poppler renderings at `pdftoppm -png -singlefile -scale-to 1750` and checked the 64 resulting crops. The rectangles use a 1353 by 1750 image and a top-left origin. The fixed selection is in tnum_spots.py.

| ID | Printed page | Targets |
| --- | ---: | --- |
| sd | 56 | 14 distribution and yield cells, then two interest rates |
| tt | 89 | All 15 figures from the senior note liabilities table and the first fair-value asset figure, including five negative figures in the first table |
| laon | 75 | 16 residential mortgage allowance values, including eight negatives |
| dotted | 2 | 16 publication references, including ranges |

Pass the folder of full-name `.layout.json` files generated with `--words` to `python3 tnum_spots.py OUTPUT_DIRECTORY`. Each printed box receives visible, unexcluded words with centers inside the rectangle, ordered from left to right. Exact match preserves sign, parentheses, decimal precision, grouping and range punctuation after ignoring whitespace and one leading dollar sign. The empty count refers to the normalized string. For example, a dollar sign alone normalizes to an empty string. The score assesses transcription at a printed location. It gives no credit for digits found elsewhere. Row or header association is outside this diagnostic. Five-digit grouped amounts, short percentages, repeated values and single-digit losses all receive equal weight.

In the fixed-fast baseline 0 of 48 amount or rate cells and 0 of 16 publication references matched. The 13 negatives are a subset of the 48. One value normalized to empty. The monetary cases and publication references warrant separate reporting.

## Type 0 subset fonts

The three development files have embedded subset CID TrueType fonts, Identity-H encoding and ToUnicode entries. They rendered legibly. A PDFium inspection exposed corrupted text before I selected these examples. I manually transcribed visual.json before inspecting the Librarian projections of these three files. The references cover 26 named rows and 42 printed values. They include a single period block for each issuer. The source sizes in visual.json refer to Poppler PNGs rendered at 1450, 1100 and 1000 pixels on the long edge, respectively.

| ID | Publisher | Scope | Values |
| --- | --- | --- | ---: |
| con | Accenture | First five current-asset rows, 2025 and 2024 | 10 |
| fr | Teck Resources | All eleven rows of the opening financial metrics table, Q3 2024 and Q3 2023 | 22 |
| thd | Home Depot | First ten state/count rows in the leftmost block | 10 |

Starting from the verified development inputs, copy the three files specified in visual.json into a new private folder as con.pdf, fr.pdf and thd.pdf. Use an independent output folder per mode. Set LIB, PDFIUM and PROGRAM to the local engine library, PDFium shared library and Librarian executable. Use source PDFs unmodified.

```sh
export OMP_NUM_THREADS=1 OPENBLAS_NUM_THREADS=1 RAYON_NUM_THREADS=1 MKL_NUM_THREADS=1
"$PROGRAM" --library "$LIB" parse "$INPUT" -o "$OUTPUT" --create-output --words --json --furniture --page-markers --jobs 1 --pdfium "$PDFIUM" --ocr=selective
python3 score_visual.py "$OUTPUT"
```

For the standard run replace the final option with `--ocr=standard --structure=all`. The fast run omits both options. The standard run changes both OCR mode and structure settings. A difference between these runs cannot isolate a single cause. This experiment used CPU affinity to one core, local model assets, a single job, and no external reader. The scorer uses the reference labels exclusively during evaluation.

* `amount_at_source` requires an exact value from visible, unexcluded words whose centers fall inside the hand-marked box, after whitespace and currency-sign removal. It retains grouping, decimal punctuation and negative parentheses. Multiple currency signs can be ignored. Extra digits fail. Denominator 42.
* `name_at_source` requires the label text in the printed box, ignoring case and collapsing spaces. Footnote numbers appended to names count as mismatches. `row_at_source` additionally requires every selected number in its own box. Denominator 26 rows.
* `exact_table_row` requires one matching label cell in a table and the expected values in consecutive cells to its right. It measures explicit table associations independently of word locations. It does not check year headings, role inference or the records command. Denominator 26 rows.
* `amount_visible` looks for each target anywhere in the Markdown, with boundaries around numeric punctuation. `name_visible` and `title_visible` use normalized substring presence. These are permissive presence checks, vulnerable to repeated text. The three title anchors include a sentence opening for thd.

Selective OCR recovered all three text anchors, 41 of 42 values in the correct boxes, 21 of 26 labels and 5 of 26 explicit table rows. The five successful table rows all came from Accenture. Teck's comparative EBITDA box contained an extra 8 alongside 417. In Home Depot all ten printed count/label pairs were present at their positions. The projection emitted zero tables on that page, and a separate unit heading remained garbled. All three pages were routed to review.

### Three-page results

| Local profile | Title anchors / 3 | Exact values at source / 42 | Exact labels at source / 26 | Exact table rows / 26 | Wall seconds |
| --- | ---: | ---: | ---: | ---: | ---: |
| Fast, no OCR | 0 | 0 | 0 | 0 | 1.0 |
| Selective OCR | 3 | 41 | 21 | 5 | 109.3 |
| Standard OCR with all structure models | 3 | 41 | 21 | 21 | 228.4 |

The fixed executable had SHA-256 `874c4d0bd548993dde9abfcf12a633affb069c517f421bbdaf7a987b3b1ba217`. These are single runs on a shared host. They describe observed resource cost for three specific development examples. Timing includes startup.

The standard profile retained all ten Home Depot rows, all five Accenture rows and six Teck rows as explicit table rows. Footnote markers on the five remaining Teck labels prevented strict matches. One of those five rows also contained an incorrect amount token. The standard table gave 986 followed by an extra 8 in the Q3 2024 adjusted EBITDA cell, then 417 for Q3 2023. The rendered cells show 986 and 417, each preceded by a dollar sign. At the second currency sign, both OCR modes emitted an 8, confidence 0.97915. Its source word index was 478 and its center was approximately (648, 256) on the 850 by 1100 render. The standard table placed that word in the preceding column. The page-level review reason referred to local OCR generally. All 42 target values were individually findable somewhere in both OCR Markdown exports, which illustrates the limitations of a presence check.
