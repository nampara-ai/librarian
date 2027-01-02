# Adaptive rendering check for Librarian

This small Linux CPU experiment uses five hash-verified public PDF pages and two recognition paths from [Librarian at fdae534f](https://github.com/nampara-ai/librarian/tree/fdae534fbfb53e705bf1f03f6ec6f4da9bcc903d/tools/meridian). Two large pages exercise the budget. Two ordinary pages exercise the default path. A white page checks blank detection. The measured outcomes cover these pages and configurations. GPU memory, PP-OCRv5 mobile, Studio, ParseBench and OpenOCRv2 accuracy are outside the experiment.

## CPU measurements

Each fraction counts visible phrases matched in their annotated locations. The scorer normalizes case and punctuation and requires consecutive whole-word tokens. Each method uses the same public phrases. The expected text and boxes go to the scorer after OCR. The controls are a small convenience sample.

### Meridian Tesseract acquisition

| Method | USGS | Census | NASA | Fed | Total | Blank verified |
|---|---:|---:|---:|---:|---:|---:|
| Fixed 180 DPI | 5/6 | 4/6 | 6/6 | 3/4 | 18/22 | 1/1 |
| X formula | 3/6 | 5/6 | 6/6 | 3/4 | 17/22 | 1/1 |
| Strict 5 MP | 3/6 | 5/6 | 6/6 | 3/4 | 17/22 | 1/1 |
| Meridian default | 4/6 | 5/6 | 6/6 | 3/4 | 18/22 | 1/1 |
| 180 DPI tiles | 3/6 | 4/6 | 6/6 | 3/4 | 16/22 | 1/1 |

The 25 cases logged 0 Tesseract timeouts. The baseline uses Meridian's Source.page at 216 DPI and the default caps. The other methods use direct composited PDFium renders. All pass pixels through Meridian's acquire with English Tesseract and disabled native text. All methods skip downstream layout, corrections and export.

### USGS poster, one physical page

| Method | Effective DPI | Largest bitmap, pixels | Total rendered pixels | Worker peak MiB |
|---|---:|---:|---:|---:|
| Fixed 180 DPI | 180.00 | 32,011,200 | 32,011,200 | 434.7 |
| X formula | 71.14 | 5,002,400 | 5,002,400 | 159.9 |
| Strict 5 MP | 71.12 | 4,997,847 | 4,997,847 | 159.9 |
| Meridian default | 110.21 | 12,002,808 | 12,002,808 | 251.6 |
| 180 DPI tiles | 180.00 | 3,159,216 | 36,127,296 | 156.1 |

The tile control splits oversized pages into an even grid with a 72-pixel halo, renders each clipped PDF region sequentially and keeps words whose centers fall in each tile's core. It uses 12 renders for USGS and four for Census. Tile boundaries, word order and local segmentation can affect the score.

### Optional PP-OCRv6 small Spotter

| Method | USGS hits | USGS tensor | Census hits | Census tensor |
|---|---:|---|---:|---|
| Fixed 180 DPI | 5/6 | 1 × 3 × 672 × 960 | 6/6 | 1 × 3 × 960 × 960 |
| X formula | 6/6 | 1 × 3 × 672 × 960 | 6/6 | 1 × 3 × 960 × 960 |
| Strict 5 MP | 6/6 | 1 × 3 × 672 × 960 | 6/6 | 1 × 3 × 960 × 960 |
| Meridian default | 6/6 | 1 × 3 × 672 × 960 | 6/6 | 1 × 3 × 960 × 960 |

The separate Spotter run logs the actual ONNX detector input shape in batch, channel, height, width order. It uses Spotter.page, rounded boxes and Meridian's visible token filter. Tesseract fallback is disabled. The source raster changes the pixels available for recognition and the resampled detector input. The tensor shapes stayed fixed within each page.

### Follow-up on the strict 12 MP patch

I reran the USGS page once using the updated Meridian renderer. It produced 4,188 by 2,865 pixels (11,998,620 total) at 110.19231 DPI. Tesseract matched 5 of 6 phrases. The original result was 4 of 6 on a bitmap one row taller. A single case provides limited evidence about recognition quality. The integer bound held.

The separate file `strict12-usgs.json` records that run. The tested `tools/meridian/capture.py` had SHA-256 `43e10ed5ead886a0ea0db07068c896aff0015e924a0fb08133ef4aece4bc488f`. Set `PATCHED` to a checkout with that renderer and use the paths in Reproduction.

```sh
python -B dpi_compare.py "$PATCHED" "$MANIFEST" "$PDFS" 0 3 > new-strict12-usgs.json
```

## Interpretation

For a page of width `w` and height `h` in conventional PDF points, compute `s = min(target_dpi / 72, sqrt(budget / (w * h)), longest_limit / max(w, h))`. The continuous area is `w * h * s²`. The example of 30 million pixels at 180 DPI lands at 73.48 DPI for five million pixels, retaining 40.8% of the character height. Account for page rotation, effective crop and any nonstandard user units when converting to physical DPI.

The installed PDFium wrapper rounds each dimension upward. Check `ceil(w * s) * ceil(h * s)` and each side before allocating. The `fit_scale` function in `dpi_compare.py` finds a smaller legal scale when needed. Verify the renderer's actual integer geometry in any new binding. Budget the live image copies, detector activations, recognition batches, queue length and concurrent pages separately. A cap bounds one output surface. Embedded image decoding can still allocate additional memory.

Meridian's `tools/meridian/capture.py` lines 143-164 already apply the square-root adjustment to PDF renders with a 12,000,000 pixel budget and side limit 12,000. Its CLI requests 216 DPI by default. For already-rasterized inputs, the image path decodes and composites before shrinking. An existing word crop has a fixed source resolution.

At the original revision the chart retry at `tools/meridian/meridian.py` lines 130-140 requests two thirds of the original DPI. For the USGS page, 216 and 144 DPI both hit the cap at about 110.21 effective DPI, 4,188 by 2,866. This is a geometric check on the retry code path. Whether a given chart triggers that path depends on layout analysis. Record the effective scale and skip redundant retries. Consider a fresh, high-resolution PDF render of an uncertain visible rectangle with padding, mapping evidence back to the original page. Meridian's review tiles in `tools/meridian/tiles.py` currently use the existing composite.

The native Rust scan path in `crates/librarian-native/src/parse/scans.rs` calls `parse/pictures.rs` lines 93-111. It targets 200 DPI with width clamped to 900 through 2,600 and maximum height 4,200. That module's `mark_crop` already targets 1.2 million pixels at up to eight pixels per point for local details. Native `ocr/paddle.rs` lines 1015-1053 resize the detection view separately, targeting 44% of the long edge clamped to 960 through 2,048, capped at source size and rounded to a multiple of 32. A larger second view is possible for small detections.

## Reproduction

Use the pinned Librarian source checkout and the [public-control manifest](https://github.com/nampara-ai/librarian/blob/afbf4579b25bbac0d339c476991c7d731e690563/docs/visible-print/manifest.json). Obtain each original from its manifest URL and name it `<id>.pdf`. The programs verify SHA-256 for the manifest and all selected PDFs. The local PDFs remain outside this package.

| Manifest ID | Physical page | Purpose |
|---|---:|---|
| usgs-water-cycle | 1 | Large poster with text and illustrations |
| census-resident-growth | 1 | Large chart |
| nasa-solar-system | 2 | Columns and table |
| fed-minutes-1936 | 2 | Historical typewritten scan |
| usda-wood-17 | 14 | Blank control |

This run used Linux, Python 3.12.16, Pillow 13.0.0, NumPy 2.3.5, pypdfium2 5.13.0 with PDFium 153.0.7999.0 and Tesseract 5.5.0. The English language data had SHA-256 `7d4322bd2a7749724879683fc3912cb542f19906c83bcc1a52132556427170b2`. The optional detector experiment also used OpenCV 4.12.0, PyYAML 6.0.3, ONNX Runtime 1.22.0 and the PP-OCRv6 small model pairs for `det` and `rec` in Librarian's `crates/librarian-native/src/engine-assets.json`. Meridian checks their hashes.

Run from this directory in a Linux environment with those dependencies and set these four paths to your local files.

```sh
ROOT=/path/to/librarian
MANIFEST=/path/to/manifest.json
PDFS=/path/to/pdfs
ENGINES=/path/to/engines
export OPENBLAS_NUM_THREADS=1 OMP_NUM_THREADS=1 OMP_THREAD_LIMIT=1
python -B verify_geometry.py
python -B dpi_compare.py "$ROOT" "$MANIFEST" "$PDFS" > new-dpi-results.json
python -B detector_check.py "$ROOT" "$MANIFEST" "$PDFS" "$ENGINES" > new-detector-results.json
python -B summarize.py new-dpi-results.json new-detector-results.json
```

During the test a concurrent working copy change tightened rounding at the Meridian cap. The large USGS case and the detector process loaded the original code. I repeated the other four Meridian cases from the pinned source. Geometry, status, word counts, phrase scores and all other non-resource fields matched exactly.

Each Tesseract case runs in a fresh Python process. `worker_peak_kib` is Linux peak RSS of that worker. `child_peak_kib` is the largest peak for its children as reported by Linux, which can include memory inherited during launch. These peaks occur at different times. Summing them would misstate concurrent RAM. Single-run timings reflect a shared CPU and serve as context. No timing or memory figure estimates GPU cost.
