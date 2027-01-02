# Meridian

An independent document reader and review experiment for Librarian. Run it in a fresh directory on a local machine. It does not change the Rust application, Studio, the Fast or Standard defaults, the editorial pipeline or release packaging.

The implemented path covers physical PDF pages and Pillow-readable images, an optional trusted native PDFium path, a verified import of Librarian's positioned words, local Tesseract OCR, horizontal Latin print recognition in C, structured layout, numeric anomalies, bounded crop rereads, two kinds of chart evidence, Markdown and a local review page.

## Try it

Use Python 3.12, Tesseract 5 with English data, a C11 compiler and a writable scratch directory. These commands assume Linux. The CLI and benchmark harness are separate. Start from the repository root.

```sh
python -m venv /tmp/meridian-venv
. /tmp/meridian-venv/bin/activate
python -m pip install Pillow numpy pypdfium2 blake3
export OPENBLAS_NUM_THREADS=1 OMP_NUM_THREADS=1 OMP_THREAD_LIMIT=1
lab=tools/meridian
work=$(mktemp -d)
python "$lab/optical/train.py" "$work/optics"
python "$lab/meridian.py" read "$PDF" "$work/read" --model "$work/optics"
python -m unittest discover -s "$lab" -v
```

For another platform pass a list of licensed local training font files after the model directory. The build outputs contain executable code. Load only a trusted local build. See [optical](optical/README.md) for the alphabet, fitting process and held-out comparisons. Omitting the model leaves structural checks and page OCR available. The optical proposals then stay unresolved.

Open `review.html` beside its page PNGs. Check the original, the marked crop and each alternative. Eligible text and heading changes require a decision. Save decisions to a new JSON file, then run the following command.

```sh
python "$lab/meridian.py" apply "$work/read" "$DECISIONS"
```

Each application creates a separate edition directory keyed by the decision file. It checks the document digest and the page images involved. Return to the original reading.md to undo all edits. Table and chart changes remain advisory. Keep all derived files private. They contain source material.

## Native words and the Librarian bridge

Treat composite-only mode as the default for unknown inputs. A rendered pixel is the sole source for its page OCR. No underlying PDF text is read in that mode. It cannot certify that a redaction was correctly applied by the publisher. It also cannot certify that a detected word is real.

For an explicitly trusted, non-sensitive document with no hidden material, add `--trusted-native`. PDFium first checks geometry, annotation presence, text render mode, fill opacity and paint operations. It rejects complicated paint, images, rotations and nontrivial crops to the rendered path. The classifier is conservative and incomplete. It is unsuitable as a secrecy boundary. Never enable this option on covered or client documents.

A trusted Librarian v2 layout can supply word boxes on the same plain pages. The input BLAKE3, layout schema, page geometry and each box must agree. Use the same PDF twice in the following example. A stock parse requires a configured PDFium.

```sh
"$LIBRARIAN" --library "$LIBRARY" parse "$PDF" --words --plain --furniture --create-output -o "$work/stock" --json
python "$lab/meridian.py" read "$PDF" "$work/bridge" --model "$work/optics" --trusted-native --layout "$work/stock/$(basename "$PDF" .pdf).layout.json"
```

## What the engine records

* Page sequence is physical and starts at one. Choose pages with `--pages 2,4-7`. Pixel coordinates start at the upper left. Boxes use left, top, right, bottom. The default is 216 DPI subject to rendering limits. JSON stores actual dimensions.
* The first read records word ownership, blocks, tables, charts, warnings, timing and review events. One block owns each primary word ID exactly once. Alternate reads have separate coordinates and IDs. Image hashes bind decisions to print. Per-page JSON is written atomically before proceeding to the next page.
* A pure white render qualifies as blank. A uniform colored sheet, a failed read, visible ink without words and weak coverage receive separate evidence. A slow OCR attempt can fall back to overlapping strips with center-based assignment. The edge heuristic also catches some illustrations. It cannot prove coverage. Check `route.attempts`, `warnings` and page status. Exit 0 means all requested pages returned read or blank, 1 means partial, 2 includes source open failures.
* On an incomplete plot, a second PDF rendering attempts to recover a series at two thirds of the original DPI. Matching tick sequences stay in plot_retry. Signed table cells preserve printed numbers and header paths. Empty cells can carry an unassigned-ink warning. An inferred bar value is an interval.
* Context proposes a digit candidate. A C shape reader inspects the visible crop through a small, deduplicated set of transformations. An independent local Tesseract pass checks the crop without a numeric whitelist. Their errors correlate. Numeric context plus optical agreement can create a suggestion. Uncertain cases and identifiers keep the original. The default budget is eight candidate crops per page. It can be set with `--crops`. The optical score margin has no probability interpretation.
* Use `--no-images` for machine evaluation. It omits the local review interface and disallows applying a print decision. Use `--lang` with an installed Tesseract language pack. The structural rules remain oriented to left-to-right English print.

## Optional local vision readers

See [the local recognition guide](READERS.md) for direct word recognition, visual rereads, early exit, PDF checks and the frozen full-suite recovery experiment. These steps require additional local assets and packages. The fitted selector is specific to word crops.

## Experiments

Read [hypotheses](HYPOTHESES.md) and [OpenOCRv2 instructions](OPENOCR_SCORING.md). For local public controls use the visible-print manifest from [the separate control branch](https://github.com/nampara-ai/librarian/tree/codex/visible-print-controls-20270101/docs/visible-print). Download the original public PDFs locally under the manifest IDs followed by .pdf. The runner verifies every source digest. It passes physical page selection to the reader. Expected phrases and exclusion boxes are used by the separate scorer.

```sh
python "$lab/public_run.py" "$MANIFEST" "$PDF_DIR" "$work/public" --model "$work/optics"
python "$lab/visible_score.py" "$MANIFEST" "$work/public"
```

This experiment has no production crash isolation for defects inside a native library, general math reconstruction, handwriting model, full bidirectional layout, universal chart reader, multi-page table stitching or native Studio integration. A Python exception on one page is recorded and leaves other pages available. Rendering and OCR can dominate time and memory. Test changes on unseen documents before considering integration.
