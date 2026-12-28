# Visually labeled subset-font development pages

The source inventory is `development.tsv` from the prior Kepler financial-table development work. This is an exposed development sample. The transcription used printed page renderings exclusively. It had no access to reader predictions, native text, audit results or OCR for these labels.

## Selection

Filter to the 21 rows marked `subset_high_control`, excluding the previously labeled filenames starting with `con-`, `fr-` and `thd-`. Sort by the complete source PDF SHA-256 in ascending order, retain the first page encountered for each source identifier and take the first seven pages with eight visually distinct tabular amounts or counts. The three skipped candidates in order were `f19kcross` (cross-reference index), `ri` (four eligible common stock amounts or counts) and `mainmacro` (rates and percentages). The sample includes repeated publisher templates.

## Visual transcription

The reviewer used PyMuPDF 1.26.6 at 72 dpi for orientation and 144 dpi for close inspection. Some PDF resources generated missing-object warnings. All selected windows were legible and the reviewer rechecked the 56 crops against the transcriptions. Each rectangle uses page points from the top left in left, top, right, bottom order. The stored strings remove printed spaces used for grouping and preserve commas and parentheses.

| File prefix | Window selection |
| --- | --- |
| aa | First eight populated cells in total exposure |
| per | First eight populated cells in the property and equipment total |
| revolut2 | First eight populated attendance counts in row order |
| condensed | Revenue and cost of sales across four periods |
| ame | Gold production and sales across four periods |
| lshape | First eight exposure amounts for loans and advances |
| debt | First eight populated carrying values |

There are 48 amounts including 11 parenthesized negatives, plus eight single-digit meeting counts. Each page contributes eight windows. Evaluate using `score.py` from the visual amount checks. Set LABELS to the absolute path of this directory, SCORER to the Python scoring file and LAYOUTS to the reader's output directory containing one word-level layout for each PDF stem.

```sh
python -B "$SCORER" --truth "$LABELS/labels.json" --layouts "$LAYOUTS" --out subset-results.json
```

The scorer uses word centers, strips whitespace and keeps sign and punctuation differences. The repeated counts and related pages limit generalization. Treat this as a check of transcription in known cells. The labels carry each PDF hash and its page dimensions.
