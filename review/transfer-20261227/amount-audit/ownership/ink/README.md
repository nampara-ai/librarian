# Sign placement and wrapped amounts

Seed 721470037198. Six intact, single-page PDFs each contain 18 ruled cells, two of every style. The resulting 108 entries have distinct magnitudes. PyMuPDF writes the original characters and vector strokes directly. Text mappings stay intact. The pages vary in dimensions, column count, alignment, font size, stroke width and shading. They use Helvetica, Times and Courier in regular or bold faces.

| Style | Cases | Printed entry |
| --- | ---: | --- |
| plain | 12 | Ordinary unsigned amount |
| negative | 12 | Ordinary negative with a leading text minus |
| stroke | 12 | Leading horizontal path with 0.14 to 0.35 em of spacing |
| stroke_far | 12 | Leading horizontal path with 1.4 to 2.5 em of spacing |
| above | 12 | Leading text minus above the digits |
| below | 12 | Leading text minus below the digits |
| currency | 12 | Text minus preceding a dollar sign |
| wrap | 12 | Unsigned amount on two baselines |
| wrap_negative | 12 | Negative amount on two baselines |

The above and below groups offset the sign baseline by 1.03 to 1.46 em. Both wrapped groups break after a grouping comma or decimal point. Each closed box owns one amount. Separate marks can look like formatting or a placeholder, and two lines can suggest separate entries. The authored inventory defines the intended reading for these deliberately difficult cases. This panel measures safe handling of those cases. It cannot estimate their frequency in real documents.

## Scoring

Supply the reader with the six PDFs. Use the reference after inference. The `cell` array gives left, top, right and bottom in points from the top left of the page. Each `amount` preserves punctuation, joins wrapped parts and spells a drawn negative as a leading ASCII minus. Currency targets omit the dollar sign. The proof retains literal dollar signs, drawing paths, text runs and origin coordinates.

The optional scorer accepts one direct JSON output file named by document ID per PDF. Assign both unchanged reads and findings by the center of each read's bounding box. Score a single complete match as exact, zero reads as withheld and every other outcome as wrong. Currency also accepts the full printed dollar form. Multiple reads, fragments, lost signs and partial amounts count as wrong. The scorer reports those entries individually. A center outside every box raises an error. Measure the geometry of returned borders separately.

## Reproduction

Use Python 3.12.16, PyMuPDF 1.26.6 and pdftoppm 26.05.0. Set E to this panel directory and RESULTS to the separate direct output directory. Generate in a fresh scratch directory with assertions enabled.

```sh
python3 -B "$E/generate.py" corpus
python3 -B "$E/verify.py" corpus
python3 -B "$E/score.py" corpus/truth.json "$RESULTS"
```

The verifier checks both inventory locks and all source file hashes, text traces, closed rectangles, stroke paths, per-character ink, shape ink, 216 dpi MuPDF grayscale images and 144 dpi Poppler images. Two complete builds matched byte for byte. The scorer passed generated reference, empty and truncated-input checks. The authoring pass used no detector results.
