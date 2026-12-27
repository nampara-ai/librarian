# Local review of numbers in scanned PDFs

This optional script compares invisible numeric text with an independent reading of the visible print. It writes a JSON report to standard output. It leaves the source PDF and Librarian's readings unchanged. Use the coordinates to inspect each disagreement on the page.

## Run on a local PDF

Use Linux with Python 3.12, PyMuPDF 1.26.6, pypdfium2 5.13.0 and Pillow 13.0.0. Supply a working Librarian executable with selective OCR, its installed local OCR library, and the absolute PDFium shared library path. The script needs temporary space for a raster copy of the document and its OCR layout. Use a small batch of pages for initial checks. Set TMPDIR to an appropriate local workspace if needed.

```sh
python review.py input.pdf --binary ../safe-opt --library ../optical-lab --pdfium "$PDFIUM" > review.json
python self_test.py --binary ../safe-opt --library ../optical-lab --pdfium "$PDFIUM"
```

The first command rasterizes each page to grayscale using PDFium, capped at 2.7 times the size in points and 2,600 pixels on the long edge. It parses a temporary image-only PDF with one local worker and selective OCR. The second command runs an end-to-end fixture with two deliberate digit changes, verifies the expected alerts, and checks the input bytes and default redaction.

Use `--show-values` when a trusted reviewer needs both readings in the report. By default the script omits both strings. Sensitive content can appear in the temporary files and in reports with this option enabled.

## Interpret the output

Each page includes notices and comparisons. Each comparison gives the hidden token's left, top, right and bottom bounds in PDF points relative to the top left of the displayed page. The review flag is true for any of the following reasons.

* `different_digits` indicates a difference in the digit sequence.
* `different_symbols` indicates a difference in signs, letters, separators or other symbols.
* `missing_print_digits` means the independent reader supplied no digits at that position.
* `low_ocr_confidence` means both strings agree and the lowest overlapping OCR confidence is below 0.50.

A reviewer can start with digit and symbol conflicts and inspect low-confidence or unreadable areas separately. The script preserves every alert. Check the printed image and authoritative records before relying on a disputed number.

The script inspects invisible text, very low opacity text and possible text under image overlays. It groups nearby horizontal characters and compares them with overlapping OCR words. Unicode compatibility normalization removes spacing distinctions in the comparison, maps the mathematical minus sign to the hyphen, and preserves signs, punctuation and letter case. Notices identify missing candidate text, missing OCR words, rotated pages and some unsupported directions. Dense tables, irregular glyph placement, overlapping labels, transparent images, skew, vertical or rotated text, accidental number-like words and absent or displaced text can create false alerts or hide discrepancies. Matching text can contain the same error in both readings. A page without comparisons has no verified coverage.

## Post-hoc diagnostic

The paired diagnostic reuses the image-only OCR layouts from the candidate ledger-blind run. It bypasses the standalone command's additional render pass. The command itself has a separate small integration test. The diagnostic takes the source image digest from the manifest to pair each hidden-layer PDF with the independently parsed image-only copy. It never imports the document generator.

To reproduce, first generate and parse the sibling ledger-blind suite using its own instructions. In a fresh copy of this directory with review.py and diagnose.py, run the commands below. Preserve supplied aggregate report files in another directory. The diagnostic refuses to overwrite existing files.

```sh
python diagnose.py predict
python diagnose.py score
```

The first command seals predictions using the input PDFs, candidate image-only OCR layouts and manifest. The second command verifies the seal and opens reference labels for scoring. The local diagnostic_private.json contains per-token digests and decisions. Keep it private. The seal.json and report.json files record the aggregate evidence. The printed sample consists of 16 synthetic forms rendered once per form, each paired with three kinds of hidden transcript. Treat the layer variants as matched observations. The underlying stale and noisy errors partly overlap. The Wilson intervals describe page alert rates within a group. They cannot estimate performance on new real-world scans.

The original run flagged 1 of 192 correct fields across 16 clean pages for low OCR confidence. It caught all 48 stale values with one additional confidence alert and flagged all 16 stale pages. It caught all 96 changed values in noisy layers with one confidence alert and 204 additional alerts from number-like corrupted labels. Those additional alerts count against precision. Noisy-layer precision was 96 out of 301. Review workload on corrupted text needs separate validation on fresh documents. This test measures manual-review alerts. The script makes no corrections.

## Independent end-to-end check

The second diagnostic uses ReportLab 4.4.10 to write six pairs of synthetic business PDFs in memory and a temporary directory. Each pair has identical visible text at a fixed position. The correct copy and the corrupted copy carry separate native, invisible transcript layers. The corrupted copy changes an amount, a date and a punctuation or sign character while keeping three control values. One case shows 1,250.00 in print and 125.00 in the hidden layer. Other examples include a sign omission and a decimal point omission.

Run this command to create a new output file.

```sh
taskset -c 8 python paired.py --binary ../safe-opt --library ../optical-lab --pdfium "$PDFIUM" --output repeat.json
```

The script checks the review utility hash, verifies identical pixels within each pair, invokes the full command on every PDF, checks for source changes and report redaction, then scores alerts by vertical position. It keeps the OCR readings separate from the expected field positions. It records reason counts for changed and untouched fields. Pick an available CPU identifier to reproduce this elsewhere. The script stops launching files after 132 CPU seconds. This small check uses clear vector typography, single rows, horizontal text and exactly aligned layers. It provides little evidence about skew, image noise, overlapping columns, missing layers or field-level errors in real customer documents.

The first run located all 72 field observations across 12 PDFs and flagged all 18 deliberately changed values. It classified 6 changed amounts and 6 altered dates as digit mismatches and all 6 punctuation or sign changes as symbol mismatches. It flagged none of the 36 clean observations or the 18 unchanged fields on the conflicting pages. Treat the 6 original forms as the independent units.
