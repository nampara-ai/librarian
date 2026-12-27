# External scan diagnostic

Attribution: SoMark, [DocParsingBench (2026)](https://huggingface.co/datasets/SoMarkAI/DocParsingBench), revision 907ca67e0dce06cf2bfcc51b3335b0b3b1f3e3f7, [ODC-BY](https://opendatacommons.org/licenses/by/1-0/). Preserve this attribution with the results. Store all inputs, labels, caches, parser output and diagnostics in a private scratch area.

## Design

The sampling script ranks image stems by the SHA-256 digest of the UTF-8 string "librarian-sm1/" followed by the stem. It takes eight per stratum with no inspection of labels or parser output. The ten strata cover contracts, standards, legal provisions, financial reports, research reports, manufacturing forms and receipts, operating instructions, patents, scanned education materials and English education materials. The collection includes Chinese and English text. Source families can share templates or documents. Treat these pages as a small diagnostic.

Every source raster becomes one image-only PDF. Pixels retain their dimensions, white replaces transparency, the long rectangle fits a 595 by 842 point frame and the page has no hidden text layer. This measures raster reading and layout. Keep the scorer frozen before evaluating builds. Report every attempted profile, failure and retry. Use a new source for subsequent tuning checks.

## Run in scratch storage

Use Python 3.12 with zlib 1.4 and Pillow 13.0.0 for preparation, PyMuPDF 1.26.6 and numpy 2.3.5 for screening. The parser wrapper and scorer use the environment from prepare_dp.sh. Set REPO, LIB, APP, DP and PB to absolute paths for the checkout, library, executable, DP-Bench folder and ParseBench data folder. Set PY to the absolute path of the DP-Bench environment's Python executable.

```sh
umask 077
B="$REPO/tools/bench/comparison"
"$PY" -B "$B/test_score_somark.py"
python3 -B "$B/prepare_somark.py"
OPENBLAS_NUM_THREADS=1 python3 -B "$B/screen_somark.py" --dp "$DP/pdfs" --pb "$PB" > screen.json
taskset -c 0-3 "$PY" -B "$B/run_somark.py" --repo "$REPO" --binary "$APP" --library "$LIB" --mode structure --jobs 4 --out first
```

The runner verifies the sample and engine pins, stages independent copies, hides auxiliary executables, checks each parser status and fingerprints the generated Markdown. Successful runs retain private predictions under md and an aggregate report. Choose a fresh output directory per run. To compare two successful runs offline, use the following command.

```sh
"$PY" -B "$B/score_somark.py" --repo "$REPO" --before first/md --after second/md > paired.json
```

The overlap screen reports pairs of 64 by 64 rendered grayscale thumbnails with centered cosine similarity of at least 0.92. Blank thumbnails contribute zero. This can miss rotated, cropped or reformatted content and cannot establish third-party training separation.

## Interpretation

The figures are local diagnostic measures. Keep them separate from the official benchmark results, ParseBench scores and vendor comparisons. The shared Markdown converter in score.py handles pipe tables. HTML parsing removes markup. Both references and predictions use NFKC normalization, case folding, visible link labels and removal of common emphasis delimiters.

Text similarity averages one normalized Levenshtein similarity per page over alphanumeric characters in document order. It ignores punctuation and whitespace. Numbers count regex matches for digit sequences with adjacent signs, decimal separators and percent symbols. They include page numbers and dates. Headings use exact whitespace-insensitive text in ATX Markdown or HTML headings. Heading levels, bold and italics are outside this measure.

Table pages count page-level table presence. Cells count nonempty cell strings. Rows compare entire ordered sequences of cell text, row spans and column spans, retaining blank positions within nonempty rows. All five count measures use per-page multiset intersection with micro F1 across the sample. Every extra occurrence counts against precision. Reordering rows or moving a value between tables on the same page can preserve a score. These metrics leave source association, numeric sign conventions and legal critical fields for separate review.
