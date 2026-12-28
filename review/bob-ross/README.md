# Image and Vision Investigation — Handoff Report

**Date:** 2026-12-28  
**Branch:** `bob-ross/images-and-vision`  
**Base revision:** `71b0b2568d5d292c76b8026f98da0b5fd7ca2b0c` (`origin/main` was at `86d5a88d24704bfdb9b376d01370d8bf235bc52d`, four commits ahead from PR #132)  
**Test hardware:** Linux x86_64 devbox (`Linux-6.18.65-x86_64-with-glibc2.39`, Python 3.12.16, Pillow 13.0.0, Rust 1.96.0); Apple M2 Mac mini (8 GB) check remains for Root (Section 5).

---

## 1. Commit Order and Dispositions

Every code commit bundles its minimal unit tests and matching updates to `README.md`, `docs/PARSING_FOUNDATION.md`, `docs/PDF_STUDIO.md`, and `docs/RUST_FOUNDATION.md`. No `Cargo.toml` or `Cargo.lock` dependencies were added or changed.

| Order | Commit | Scope | Disposition |
| ---: | --- | --- | --- |
| 1 | `00e734e` | Composed PDF figure extraction in archival pipeline (`extract/pdf.rs`) + touching figure callout attachment (`layout/reconstruct.rs`) | **Adopt** |
| 2 | `98a9b91` | Region-segmented directional Studio visual diff (`removed`/`added`/`changed` + block links) and pixel-verified `Kind::Picture` changes (`studio/compare/mod.rs`, `studio/comparison/mod.rs`, `cli/studio/comparison/details.rs`) | **Adopt** |
| 3 | `72bded3` | Preserve explicit non-empty descriptions on small status icons, suppress decorative marks, and route unlabelled inline HTML images to `vision` (`office/html.rs`, `office/build.rs`, `office/docx.rs`, `office/pptx.rs`, `office/odf.rs`, `extract/html.rs`) | **Adopt** |
| 4 | `6dca0bd` | Decode TIFF `Rational` `XResolution`/`YResolution` aspect ratios (in both `parse/frames.rs` and `extract/structured.rs`) and add spec-compliant tiled LZW TIFF decoding (including `Predictor=2` and controlled refusal on truncated streams) | **Adopt** |
| 5 | *(this commit)* | Independent image & vision trial generator/runner (`tools/bench/vision_trial.py`) and this handoff report (`review/bob-ross/README.md`) | **Adopt** |

### Open Leads Held / Retired

| Lead | Finding | Disposition |
| --- | --- | --- |
| **Lead A** (Picture descriptions across reading copy, plain text, search, and audio) | Studio carries manual `alt` text cleanly into both `edition.md` and `text.md` (verified live); `Content::Figure` carries `alt`/`caption`/`description` into search and listenable text (`export --format txt`). However, PDF picture description itself is still unconnected in `parse` and the fast pipeline (`docs/PARSING_FOUNDATION.md` §1), so PDF figures emit placeholder `![Illustration on page N](assets/...)` which `export --format txt` reads aloud literally. Fixing HTML library table-cell icons (`72bded3`) closed the silent `"Status, blank"` gap for HTML imports. | **Hold** automatic PDF picture description until a local/remote vision model trial passes `tools/bench/vision_trial.py` specimens |
| **Lead B** (Obsolete `alt` text contradicting pixels, e.g., red lamp labelled `"Operational"`) | Deterministic HTML/Office parsing cannot detect when an author's `alt` attribute contradicts the image pixels; included as a live control in `status_register.html` (`Pump C`) for future vision-model verification. | **Hold** for vision-model evaluation |
| **Lead D** (Early OCR detector swap) | On release builds on Linux x86_64, `parse` without OCR takes 144.9 ms on a 2-page PDF (`open` 5.7 ms, `extract` 2.7 ms, `layout` 5.0 ms). With `--ocr`, total time is 3.32 s (`extract` 1.68 s across 2 pages; single TIFF page `extract` 986 ms, total 2.55 s). Consistent with earlier findings (`review/frontier/README.md`) that a smaller 1.8 MB detector saves ~26 ms/page while missing 6/100 pages, swapping detectors now has poor cost/accuracy payoff. | **Retire** detector swap on current PP-OCRv6 small baseline |

---

## 2. Claims, Root Causes, Reproductions, and Falsification Criteria

### 2.1 The Second Impression (Shared PDF XObject + Separate Vector Overlays)

1. **Archival PDF extraction stripped vector arrows and caused asset/cache collisions (`extract/pdf.rs`):**
   - **Root cause:** When a PDF page had `paths <= 12` and single-column text (`complex == false`), `extract/pdf.rs` called `image.get_processed_image(&pdf)`, extracting the raw embedded XObject bitmap without page-stream vector arrows, clipping paths, overprints, or annotations. On `veterinary_inside.pdf` (2 pages) + `veterinary_inside_moved.pdf` (Page 2 arrow moved +1 inch), all four pages collapsed to one bare-horse PNG (`7558e748...png`, **0 red arrow pixels**). With vision enabled, `inference_cache` (keyed by `(image, native_text)` in `provider.rs`) would return Page 1's answer for Page 2 and return a stale answer after moving Page 2's arrow.
   - **Fix (`00e734e`):** Render the composed PDF page via `crate::parse::render_page` (which includes vector paths, clipping, form appearances, and visible annotations) and crop each merged figure region expanded with touching vector paths and non-link annotations.
   - **Verification:** `veterinary_inside.pdf` + `veterinary_inside_moved.pdf` in archival mode now produce 3 distinct composed PNGs (`7fb897f0...`, `d67b59b8...`, `a87a3aa6...`) with 2,706 / 2,703 / 2,721 red arrow pixels respectively.
   - **What would change our mind:** Any PDF where `composed_figures` crops off valid artwork outside the 4 pt touch radius or significantly regresses archival extraction memory/time on large multi-figure books.

2. **Margin-crossing arrows clipped asymmetrically (`layout/reconstruct.rs`):**
   - **Root cause:** `reconstruct.rs` discarded every merged drawing cluster with area `< 1%` of page area (~4,847 pt² on US Letter) before checking overlap with existing figures, and ignored touching `page.rules`, `page.fills`, and visible `page.overlays`. On `veterinary_margin_arrow.pdf`, Page 1's left-margin arrow (4,872 pt²) expanded the figure to `447.8 pt` wide, while Page 2's symmetric right-margin arrow (4,466 pt² < 1%) was dropped, clipping the figure at `400.0 pt` and cutting off the margin shaft.
   - **Fix (`00e734e`):** Added a bounded (4-pass) callout attachment step after figure assembly that attaches touching vector drawings, short rules/fills, and visible `OverlayKind::Markup | Other` annotations subject to strict guards (area < 70% page, bounded growth <= 35% page width/height, no new table overlap, and `< 4` newly covered running body words).
   - **Verification:** `veterinary_margin_arrow.pdf` now yields symmetric `[447.8, 447.8]` pt figures in `parse`, `studio preview`, and `studio export`, with zero native word accounting failures.
   - **What would change our mind:** A regression on `opendataloader-bench` holdout TEDS/NID/MHS or a figure swallowing a neighboring caption or table border on unseen documents.

3. **Additional Second Impression variants audited:**
   - **Annotation arrows (`veterinary_annot_arrow.pdf`), faint arrows (`veterinary_faint.pdf`), clipped arrowheads (`veterinary_clipped_head.pdf`), no-arrow (`veterinary_no_arrow.pdf`), two-targets (`veterinary_two_targets.pdf`), flattened (`veterinary_flattened.pdf`):** Verified via `rip` + `studio export`; every two-page variant produced two distinct composed PNGs (`p1-e2.png` != `p2-e2.png`), including PDF `/Line` annotation arrows (`render_annotations(true)` enabled by default in `pdfium-render` 0.9.5).
   - **Studio warm-cache vs cold-cache reread:** Verified `studio reread --mode focused` on `veterinary_inside.pdf` keys OCR observations in `studio/observations.rs` by `(source_blake3, reader_id, width, height, color, raw_pixels)`. Cold run: `cached=0, recognized=2`; warm repeat on identical project: `cached=1, recognized=1`.

### 2.2 Studio Visual Comparison ("Happy Little Tree" & Fixed-Text Controls)

- **Root cause:**
  1. `librarian-core/src/studio/compare/mod.rs` only emitted `Kind::Picture` when `x.crop != y.crop || e.image_asset != f.image_asset`. Two PDFs with altered pixels inside the same picture crop (e.g. `veterinary_inside` vs `veterinary_inside_moved` or `veterinary_reordered`) reported `counts: {}, changes: []`.
  2. `studio/comparison/mod.rs` (`Appearance::inspect`) collapsed all differing pixels on a page into one single bounding box without ink polarity: `proof_two_corners.pdf` vs `proof_without_tree.pdf` collapsed two small corner marks into a `494 × 682 pt` full-page box, and `proof_with_small_tree.pdf` vs `proof_without_tree.pdf` could not report that the corner tree was **removed**.
- **Fix (`98a9b91`):**
  - Added `VisualRegion` (`kind: removed | added | changed`, `bbox`, pixel polarity counts `left_only_pixels` / `right_only_pixels` / `modified_pixels`, and overlapping visible `left_blocks` / `right_blocks`, capped at 64 regions with `omitted_regions`) to `Visual` using a 4×4 pixel grid with polarity-aware connected-component BFS.
  - Added pixel-verified `Kind::Picture` reporting in `Appearance::inspect` using the already-rendered comparison rasters (zero extra PDF renders).
  - Updated CLI interactive comparison detail view (`crates/librarian-cli/src/studio/comparison/details.rs`).
- **Verification:**
  - `proof_with_small_tree` vs `proof_without_tree`: 1 region, `kind: "removed"`, `x=543.9, y=37.7, w=22.3, h=30.3 pt`, `826 left_only / 0 right_only`.
  - `proof_two_corners` vs `proof_without_tree`: 2 separate `removed` regions (`18.6 × 18.6 pt` bottom-left, `22.3 × 30.3 pt` top-right).
  - `veterinary_inside` vs `veterinary_inside_moved`: `counts: {"picture": 1}`, 2 regions on page 2 both linked to `["p2-e2"]`.
  - `veterinary_inside` vs `veterinary_reordered`: `counts: {"picture": 2}`.
  - Fixed-text controls: reversed wiring arrow (2 pinpoint `13.6 × 11.8 pt` arrowhead regions linked to `p1-e1`), moved radio button (2 `8.0 × 8.7 pt` regions: `removed` + `added`), separated shaded matrix `R1C1 -> R3C3` (2 regions: `removed` + `added`), corner-touching shaded matrix `R1C1 -> R2C2` (1 contiguous `119 × 79 pt` region on `p1-e1` with balanced `left_only=5641 / right_only=5598` — honest boundary where cells touch at a shared anti-aliased vertex), and surrounding-page text control (`counts: {"rewrite": 2}`, **0 picture changes**, unchanged tree has 0 changed pixels).
- **What would change our mind:** Noise on slightly shifted scans producing excessive fragmented regions (>64) or false-positive `Kind::Picture` flags on unchanged figures.

### 2.3 Lead B — HTML and Office Small Status Icons & Inline Unlabelled Images

- **Root cause:**
  1. `office/html.rs` dropped any `<img>` with `width <= 24` or `height <= 24` before checking explicit non-empty `alt` text (blanking `| Pump A | Failed |` to `| Pump A |  |`), and silently dropped non-small unlabelled inline `<img>` inside paragraphs (`<p>Inline unlabelled diagram: <img width="400" height="240"></p>`). `office/docx.rs`, `office/pptx.rs`, and `office/odf.rs` similarly dropped small icons before checking explicit descriptions.
  2. `extract/html.rs` (used by `librarian clean` library imports) used `inner_text(cell)` for `<td>`/`<th>` (ignoring `<img alt="Failed">` completely so audible export read `"Status, blank."` and `librarian search "Failed"` returned `[]`) while emitting `<img alt="">` and `<img role="presentation" alt="Ignored">` as figures (so audible export spoke `"Ignored"`).
- **Fix (`72bded3`):** Preserve explicit non-empty `alt`/`aria-label` (or `title` when `alt` is absent) on small non-decorative icons; suppress explicitly decorative marks (`alt=""`, `role="presentation"`, `role="none"`, `aria-hidden="true"`); count described-icon table cells; queue unlabelled non-small inline HTML images so they emit `Role::Picture` and route to `Tier::Vision` without breaking character accounting.
- **Verification:** Both `parse` and `clean`/`export --format txt`/`search` now preserve `Failed` and `Operational`, omit decorative icons, route unlabelled inline diagrams to `vision`, and return search hits for `"Failed"`.
- **What would change our mind:** Web pages where spacer/tracking icons carry junk non-empty `alt` strings (such as `"spacer"` or filenames) polluting table cells; note `office/build.rs::filed()` already filters filename-like `alt` strings on standalone pictures.

### 2.4 Lead C — TIFF Rational Aspect Ratio & Tiled LZW Decoding

- **Root cause 1 (Half-row fax aspect ratio):** `parse/frames.rs::stretch()` called `decoder.get_tag_f64(Tag::XResolution)`. In `tiff 0.11.3` (`decoder/ifd.rs`), `Value::into_f64()` only matches `Value::Double` and returns `Err(InvalidTypeForTag)` on `Value::Rational(num, den)`. Because TIFF 6.0 defines `XResolution` (282) and `YResolution` (283) as `RATIONAL`, `stretch()` always returned `1.0` on standard TIFFs, leaving 204×98 DPI half-row fax pages squished 2× (`450 × 150 pt`). `extract/structured.rs::tiff()` also discarded `ratio`.
- **Root cause 2 (Refused tiled LZW TIFF):** Verified on both Pillow-assembled and pure `libtiff-6.3.0` (`TIFFWriteEncodedTile`) tiled LZW TIFFs (every tile verified pixel-identical in libtiff and containing a valid EOI code `257`). `tiff-0.11.3`'s `expand_chunk` reads tiled images row-by-row into small buffers (`is_output_chunk_rows == false`), hitting an upstream bug in `weezl-0.1.12/src/decode.rs` (lines 832 and 1138): when all compressed bytes of a tile are already buffered inside `weezl`'s 64-bit `code_buffer` (`inp == &[]`, so `o_in == inp.len() == 0`), `weezl` initializes `status = NoProgress`, decodes a full row into `out`, exits on full buffer, and fails to clear `NoProgress` because it checks only `o_in > inp.len()` and not `o_out > out.len()`. `tiff-0.11.3`'s `LZWReader::read` turns that `NoProgress` into `UnexpectedEof("no lzw end code found")`.
- **Fix (`6dca0bd`):**
  - Read `Value::Rational` / `SRational` / numeric variants in `parse/frames.rs::stretch()`, and apply vertical aspect scaling in `extract/structured.rs::tiff()`.
  - Added a bounded, spec-compliant TIFF 6.0 MSB LZW tile decoder (`decode_tiff_lzw` + `tiled_lzw`) in `parse/frames.rs` handling chunky/planar layouts, 1/2/4/8/16-bit samples, `Predictor=2` horizontal differencing, `WhiteIsZero`, palette color maps, partial right/bottom edge tiles, and controlled errors on truncated/corrupt streams.
- **Verification:**
  - `tiled_lzw.tif` and `tiled_lzw_pred2.tif`: baseline refused both (`rc=1`, `no lzw end code found`); candidate decodes both cleanly with `1.000` OCR word recall.
  - `tiled_lzw_corrupt.tif`: controlled refusal (`rc=1`, `Truncated TIFF LZW tile stream`), zero crash.
  - `half_row_fax.tif` (204×98 DPI): baseline rendered `450 × 150 pt` (aspect `0.333`, misreading `4092` as `4O92` and `2026` as `2O26`, recall `0.857`); candidate renders `450 × 312.2 pt` (aspect `0.694`, digits exact, recall `0.929`).
- **What would change our mind:** A valid tiled LZW TIFF using `Predictor=3` (floating point — currently falls back to `shaded()`) or unusual bit depths/old-style LSB LZW failing decoding.

---

## 3. Reproducible Trial Package, Commands, Versions, and Digests

The self-contained trial harness lives at `tools/bench/vision_trial.py` (Python 3.12+ and Pillow only; no copyrighted files, no private fixtures, no network calls).

```sh
# 1. Generate specimens and manifest.json outside the repository
python3 tools/bench/vision_trial.py generate --out /tmp/vision-trial-specimens

# 2. Run against baseline and candidate binaries (add --ocr when engines are installed)
python3 tools/bench/vision_trial.py run \
  --librarian /path/to/baseline/librarian \
  --library /path/to/engines-library \
  --specimens /tmp/vision-trial-specimens \
  --out /tmp/trial-baseline --ocr

python3 tools/bench/vision_trial.py run \
  --librarian ./target/release/librarian \
  --library /path/to/engines-library \
  --specimens /tmp/vision-trial-specimens \
  --out /tmp/trial-candidate --ocr

# 3. Print paired Markdown comparison
python3 tools/bench/vision_trial.py compare-runs \
  /tmp/trial-baseline/results.json \
  /tmp/trial-candidate/results.json
```

### Pinned Versions & Digests (Linux x86_64 Run)

- **Engines installed:** PDFium `8066`, ONNX Runtime `1.22.0`, PP-OCRv6 small det & rec, PP-OCRv6 tiny rec, PP-OCRv5 multilingual rec (installed via `librarian engines install`).
- **Specimen manifest (`manifest.json`) SHA-256:** `19e52594f70b300a07d892ab1db029b4de78866c226bc518f23506a10368be88`
- **Baseline release binary (`71b0b256`, thin LTO) SHA-256:** `3bc63a6a66d0d4ceee42b52c679b70861432f928afc0f1671ae2c143eb57f3fe`
- **Candidate release binary (`6dca0bd`, thin LTO) SHA-256:** `4f2d193ecf6e8370afe1f4060d619e3fcda95a6333a45655deb63d471b38bddf`
- **Validation checks run on candidate:** `cargo fmt --all -- --check` (pass), `cargo clippy --workspace --all-targets -- -D warnings` (pass), `cargo test --workspace` (pass; 60/60 `librarian-native` unit tests, 3/3 persistence integration tests, 56/56 `librarian-core` unit tests), `ruff check --config tools/ruff.toml tools/bench/vision_trial.py` (pass).

---

## 4. Paired Results, Cost, Adverse Cases, and Untested Scope

### Paired Trial Matrix (Linux x86_64 Devbox, Release Binaries, `--ocr` Enabled)

| Check | Baseline (`71b0b256`) | Candidate (`6dca0bd`) | Notes |
| --- | --- | --- | --- |
| `second_impression_archival_distinct_composed` | FAIL | PASS | 1 bare horse (0 red px) -> 3 distinct composed PNGs (2706/2703/2721 red px) |
| `second_impression_margin_arrows_unclipped` | FAIL | PASS | Page widths `[447.8, 400.0]` -> `[447.8, 447.8]` pt |
| `happy_little_tree_removed_corner` | FAIL | PASS | 0 regions -> 1 `removed` region (`22.3 × 30.3 pt`, 826 left-only px) |
| `proof_two_corners_separated` | FAIL | PASS | 1 full-page box -> 2 separate `removed` corner regions |
| `second_impression_studio_compare_moved_arrow` | FAIL | PASS | `counts: {}` -> `counts: {"picture": 1}`, linked to `p2-e2` |
| `second_impression_studio_compare_reordered` | FAIL | PASS | `counts: {}` -> `counts: {"picture": 2}` |
| `control_wiring_reversed_arrow` | FAIL | PASS | 2 pinpoint `13.6 × 11.8 pt` arrowhead regions linked to `p1-e1` |
| `control_matrix_shaded_square` | FAIL | PASS | Separated `R1C1->R3C3`: `removed` + `added`; touching `R1C1->R2C2`: balanced 5641/5598 px |
| `control_radio_selection` | FAIL | PASS | 2 `8.0 × 8.7 pt` regions: Option 1 `removed`, Option 2 `added` |
| `control_surrounding_text_only` | PASS | PASS | Control: `counts: {"rewrite": 2}`, 0 picture changes, tree untouched |
| `html_small_status_lamps_and_inline_unlabelled` | FAIL | PASS | `Failed`/`Operational` kept, `alt=""`/`role="presentation"` omitted, 2 pictures, `vision` tier |
| `html_library_status_lamps_audible_and_searchable` | FAIL | PASS | `"Status, blank"` -> `"Status, Failed."`, search hits `0` -> `1` |
| `tiff_tiled_lzw_decodes` | FAIL | PASS | Both `Predictor=1` and `Predictor=2` decode with `1.000` OCR word recall |
| `tiff_corrupt_controlled_refusal` | PASS | PASS | Controlled `rc=1` (`Truncated TIFF LZW tile stream`), zero crash |
| `tiff_half_row_fax_aspect_restored` | FAIL | PASS | Height `150.0` -> `312.2 pt` (ratio `0.694`), OCR recall `0.857` -> `0.929` |
| **Total** | **2 / 15** | **15 / 15** | **Zero crashes, zero accounting failures** |

### Timing & Memory Cost (Linux x86_64 Devbox)

| Metric | Baseline (`71b0b256`) | Candidate (`6dca0bd`) | Delta |
| --- | ---: | ---: | ---: |
| Peak child RSS across full run (`--ocr`) | 366.8 MB | 374.7 MB | +7.9 MB |
| Archival two-doc extraction (`veterinary_inside` + `moved`) | 682.4 ms | 996.6 ms | +314.2 ms (composed PDFium render vs raw XObject) |
| `parse` margin-arrow PDF (no OCR) | 169.7 ms | 168.3 ms | -1.4 ms |
| `studio compare` happy little tree | 108.3 ms | 110.0 ms | +1.7 ms |
| `studio compare` two corners | 106.0 ms | 105.1 ms | -0.9 ms |
| `studio compare` moved arrow (2 pages) | 143.0 ms | 144.9 ms | +1.9 ms |
| `parse` HTML status register | 41.3 ms | 34.7 ms | -6.6 ms |
| `parse --ocr` stripped deflate TIFF (control) | 2612.3 ms | 2494.6 ms | -117.7 ms |
| `parse --ocr` tiled LZW TIFF | *(failed)* | 2591.6 ms | now succeeds |

### Untested Scope

- **Apple M2 Mac mini (8 GB) execution and Apple Vision (`vision-worker.swift`)**: Not runnable on Linux x86_64.
- **Full `opendataloader-bench` (200 PDFs, odd/even split) and 1,699-file robustness sweep**: Benchmark corpora are not mounted in this devbox; callout-attachment guardrails were verified by unit test and specimen suite, and should be included in Root's standard benchmark check before merging `00e734e`.
- **Live vision-model (Gemini / local VLM) judgment**: No remote provider key or VLM weights were called; `tools/bench/vision_trial.py generate` writes the full Second Impression, faint/clipped/no-arrow/two-target, Happy Little Tree, and obsolete-alt HTML specimen set with `manifest.json` ground truth ready for Cursive's Gemini vision trial.

---

## 5. Integration Notes and Shortest Remaining Mac Check

### Conflicting Files Against `origin/main` (`86d5a88d`)

- **Rust source files:** Zero overlap with `71b0b256..origin/main` (PR #132 touched only `crates/librarian-core/src/records*`, `crates/librarian-app/src/lib.rs`, `crates/librarian-cli/src/{main,parse_cmd,terminal}.rs`).
- **Documentation files:** `README.md`, `docs/PARSING_FOUNDATION.md`, and `docs/RUST_FOUNDATION.md` were also modified on `origin/main`; each conflict is confined to separate paragraphs/table rows and merges cleanly.
- **Dependencies:** None added, removed, or bumped.

### Shortest Remaining Check on the 8 GB Apple M2 Mac mini

```sh
# 1. Build release binary on arm64 macOS
cargo build --release -p librarian-cli --bin librarian

# 2. Generate specimens and run the 15-check suite (with installed Mac engines)
python3 tools/bench/vision_trial.py generate --out /tmp/vision-trial-specimens
python3 tools/bench/vision_trial.py run \
  --librarian ./target/release/librarian \
  --library "$LIBRARIAN_TEST_LIBRARY" \
  --specimens /tmp/vision-trial-specimens \
  --out /tmp/vision-trial-mac --ocr

# 3. Optional: check opendataloader-bench holdout invariance for commit 00e734e
python3 tools/bench/benchmark.py \
  --librarian ./target/release/librarian \
  --bench /path/to/opendataloader-bench \
  --out /tmp/vision-bench-mac
```

Confirm: (a) `15/15` pass on arm64 macOS with peak RSS well within the 8 GB unified memory budget, (b) Apple Vision (`--reader vision`) produces clean readings on `half_row_fax.tif` and `tiled_lzw.tif`, and (c) `00e734e` causes zero holdout score or accounting regressions on `opendataloader-bench`.

---

## 6. Cycle 2 Investigation & Examiner v2 (`librarian.vision-trial-run.v2`)

All Cycle 1 (`Examiner v1.0`, `librarian.vision-trial-run.v1`) findings, digests, and paired `2/15 -> 15/15` results above are retained unmodified for historical traceability. Cycle 2 adds four atomic commits on top of `7414e42` to address the annotation appearance defect, strengthen the examiner with adversarial self-testing, add deterministic contradictory-icon conflict detection across HTML and DOCX, optimize composed figure crop rendering, and harden Studio visual comparison against global page shifts and lossy JPEG recompression while keeping micro-mark sensitivity.

### 6.1 Cycle 2 Commit Order and Dispositions

| Order | Commit | Scope | Disposition |
| ---: | --- | --- | --- |
| 6 | `81c9adc` | Deterministic table-column image-identity vs description conflict detection in HTML (local files + inline `data:` URIs) and DOCX embedded media (`office/icon_conflicts.rs`, `office/mod.rs`, `office/html.rs`, `office/docx.rs`, `extract/html.rs`, docs) | **Adopt** |
| 7 | `51e34a8` | Collect PDF annotation overlay bounds during non-Studio `parse` when annotations exist (`parse.rs`) and use `try_render_crop` for single-figure pages (`extract/pdf.rs`, `parse/pictures.rs`) | **Adopt** |
| 8 | `f9655db` | Global translational shift alignment with sub-pixel 3×3 Hausdorff envelope residual, lossy recompression/rendering-noise classification (`rendering_noise_only`), `max_channel_delta`, and micro-mark polarity refinement (`studio/comparison/mod.rs`, `cli/studio/comparison/details.rs`, docs) | **Adopt** |
| 9 | *(this commit)* | Examiner v2 (`tools/bench/vision_trial.py` with fixed annotation `/BBox`, graphical target/completeness verification, exact field/numeric OCR fidelity, strict controlled refusal, blinded contradictory-lamp & legitimate-reuse suite, archival TIFF pixel reconstruction, and `self-test`) plus this Cycle 2 report addendum | **Adopt** |

### 6.2 Independent Findings & Root Causes Resolved in Cycle 2

1. **The Second Impression — Annotation `/AP /N` `/BBox` defect & non-Studio margin-annotation clipping (`51e34a8` + Examiner v2):**
   - **Reproduced defect:** Under pinned PDFium 8066, the Cycle 1 `veterinary_annot_arrow.pdf` specimen placed a full-page `/BBox [0 0 612 792]` on the `/Line` annotation's `/AP /N` Form XObject while `/Rect` held the smaller arrow box, shrinking both annotation arrows to **59 red pixels** that missed the hoof completely. Replacing `/BBox` with `[rx0 ry0 rx1 ry1]` restored both arrows to **0 byte differences (`mae = 0.0`, `max_diff = 0`, 1112×731)** against the ordinary vector control on both pages.
   - **New Librarian bug uncovered by `veterinary_margin_annot_arrow.pdf`:** Adding a margin-crossing `/Line` annotation arrow revealed that `crates/librarian-native/src/parse.rs:2387` gated `pdf_overlays()` on `studio == true`, leaving `page.overlays = None` during `librarian parse` and fast `librarian clean`. As a result, margin-crossing annotation arrows were clipped to `400.0 pt` wide instead of expanding to `455.0 pt`. Collecting `pdf_overlays` whenever `studio || !page.annotations().is_empty()` (while keeping pixel-rendering `covered_slots` strictly gated on `studio`) restored full margin-crossing annotation capture (`3,732` and `3,424` exact red pixels, `0` red-pixel diff and `0.00 pt` tip delta against the vector margin control).
   - **Stronger graphical acceptance criteria:** Examiner v2 (`analyze_arrow_in_crop`) now verifies red-pixel completeness (`>= 1,800 px`), spatial span (`>= 60 pt`), arrowhead presence via perpendicular tip-vs-tail width ratio (distinguishing clipped-head shafts), single-target non-ambiguity (detecting two-target pages), and tip localization within `<= 18 pt` of the designated anatomical target (`near_forefoot`, `near_hind_foot`, `hock_moved`) and `< 35%` of the distance to wrong landmarks.
   - **Composed rendering speed (`51e34a8`):** Switching single-figure composed crops in `extract/pdf.rs` and `parse/pictures.rs` to `try_render_crop` (falling back to full-page `render_page` only for multi-figure pages or crops exceeding 75% of page area) cut the archival composed rendering overhead on `veterinary_inside` + `veterinary_inside_moved` from **+314.2 ms** (Cycle 1) down to **+28.4 ms** (`907.9 ms` baseline raw XObject -> `936.3 ms` candidate composed, `+3.1%`).

2. **The Examiner (`vision_trial.py` v2.0 + `self-test`):**
   - Replaced the Cycle 1 bag-of-tokens `token_recall` gate with `score_structured_ocr` enforcing strict ordered field-label association (`Account` -> `4092-ALPHA`, `Status` -> `VERIFIED 2026`, `Total` -> `1,234.56 USD`) and exact ordered numerical fidelity (`["4092", "2026", "1,234.56"]`), retaining `legacy_token_recall` only as a secondary diagnostic.
   - Hardened `score_controlled_refusal` to require normal error exit (`0 < rc < 128`, rejecting Unix signals such as `-11` SIGSEGV and shell codes `>= 128`), non-empty expected diagnostic stderr without panic/crash markers, and zero leftover `.md`/`.json` partial outputs.
   - Added exact pixel reconstruction checks via archival extraction (`MAE == 0.0`) across tiled LZW (`Predictor=1` and `Predictor=2`) and four archival edge cases (`mm_16bit_tiled_lzw_pred2.tif`, `planar_rgb_tiled_lzw.tif`, `bilevel_whitezero_tiled_lzw.tif`, `palette8_tiled_lzw.tif`), plus `rot90_fax_tiled_lzw.tif` (Orientation=6 + swapped 98×204 fax DPI).
   - Added `python3 tools/bench/vision_trial.py self-test`, which feeds 15 positive and poisoned/adversarial inputs directly into the scoring functions and verifies every bad answer is rejected (swapped `4092`/`2026`, transposed `1,234.65`, optical `4O92`/`2O26`, `rc=-11`, `rc=139`, empty stderr, Rust panic, partial output file, 59-px shrunken smudge, wrong-foot arrow, clipped-head shaft, and two-target ambiguity).

3. **The Contradictory Lamp (`81c9adc`):**
   - Implemented `office/icon_conflicts.rs` using canonical alpha-flattened RGB BLAKE3 digests plus 16×16 RGB thumbnail equivalence (`aspect drift <= 15%`, `MAE <= 6.0`, `max channel diff <= 32`) so exact duplicates, PNG-vs-JPEG re-encodings, and inline `data:image/*;base64` URIs match independently of filenames or explanatory text.
   - **Precision rule (zero false positives on legitimate reuse):** A `review` finding is emitted for a table column only when (a) one visual artwork class carries at least two distinct normalized labels (ignoring case, whitespace, and trailing punctuation), AND (b) at least one of those labels also appears with a visually distinct artwork class in the same column.
   - **Blinded evaluation:** On four completely blinded specimens with neutral filenames (`i_01.png`–`i_04.jpg`, `image1.png`–`image3.jpg`) and neutral notes (`blind_status_exact.html`, `blind_status_reencoded.html`, `blind_status_data_uri.html`, `blind_status_register.docx`), Librarian flags `review` with an explicit finding naming the column, conflicting rows, and labels while leaving the extracted cell text unaltered. On `legitimate_reuse_controls.html` (6 control tables: single generic placeholder avatar, mixed real portraits + shared default avatar, single generic warning glyph with unique messages, case/punctuation variants, unrelated tables reusing the same icons, and decorative icons), Librarian reports `tier: "deterministic"` with **0 false-positive warnings**.

4. **Studio Compare — Micro-Changes, Global Shift Alignment, and Compression Noise (`f9655db`):**
   - **Micro-changes:** Relaxed polarity classification when one ink polarity is strictly zero (`left_only == 0 && modified * 2 <= right_only` -> `Added`, and symmetrically `Removed`) so a 9-pixel 1.8×1.8 pt decimal point and a 70-pixel 10×10 pt checkbox tick both classify cleanly as `added`.
   - **Global shift alignment:** Added `detect_global_shift` (1D horizontal/vertical ink-projection correlation over `±16 px` refined by exact RGB L1 distance, accepted only when the symmetric 3×3 Hausdorff envelope residual drops by `>= 75%`). On a `+2 pt` (`+3.23 px`) shifted page, `shift_2pt_identical.pdf` drops from `54,126` raw changed pixels to `5` subpixel-hinted specks (`0` substantive regions after filtering isolated `<= 2 px` shifted specks), and `shift_2pt_tree_removed.pdf` cleanly isolates the single removed corner tree (`kind: "removed"`, `796 px`, `max_channel_delta: 227`, `x=543.9, y=38.4, w=22.3, h=29.7 pt`) out of `54,285` shifted pixels.
   - **Recompression noise vs real & faint edits:** Added a two-part substantive-change test (`max_channel_delta >= 52` or 3×3 signed per-channel mean difference `>= 16`). JPEG Q85 recompression of the unchanged horse (`veterinary_jpeg_q85.pdf`, `max_d = 31`, `max_3x3_mean = 11.2`) reports `rendering_noise_only: true`, `regions: []`, and `counts.picture == 0` while still recording raw `changed_pixels`; adding a moved arrow (`veterinary_jpeg_q85_moved.pdf`) or a faint 1.2 pt low-contrast arrow (`veterinary_faint_1p.pdf`, `max_d = 152`) still triggers `counts.picture == 1`.

### 6.3 Cycle 2 Paired Results, Digests, Timing, and Memory (Examiner v2.0, Release Binaries, `--ocr`)

- **Examiner v2 self-test:** `python3 tools/bench/vision_trial.py self-test` -> **15 / 15 PASS**
- **Specimen manifest (`manifest.json`, `librarian.vision-trial.v2`) SHA-256:** `34821c6b060865794e796baf640a888f6a73924efae8e48954373d96293b3a0f`
- **Baseline release binary (`71b0b256`, thin LTO) SHA-256:** `3bc63a6a66d0d4ceee42b52c679b70861432f928afc0f1671ae2c143eb57f3fe`
- **Candidate release binary (`f9655db`, thin LTO) SHA-256:** `426eb9c20011012eb6b6a41701c04d8bd79702e79f3437c29395d478d8f1f0e9`
- **Validation checks on `f9655db`:** `cargo fmt --all -- --check` (pass), `cargo clippy --workspace --all-targets -- -D warnings` (pass), `cargo test --workspace` (pass: 56/56 `librarian-core`, 64/64 `librarian-native`, 3/3 `persistence`), `ruff check --config tools/ruff.toml tools/bench/vision_trial.py` (pass).

| Check | Baseline (`71b0b256`) | Candidate (`f9655db`) | Notes |
| --- | --- | --- | --- |
| `second_impression_archival_distinct_and_localized` | FAIL | PASS | 3 distinct crops localized to `near_forefoot`, `near_hind_foot`, `hock_moved` |
| `second_impression_annot_pixel_parity_and_target` | PASS | PASS | Fixed `/BBox`: byte-exact (`mae=0.0`, `max_diff=0`) vs vector control on both pages |
| `second_impression_margin_vector_and_annot_unclipped` | FAIL | PASS | Vector `[447.8, 447.8]` & annot `[455.0, 455.0]` pt; `0` red-px diff (`3732`/`3424`), `0.0 pt` tip delta |
| `second_impression_adversarial_controls` | PASS | PASS | `no_arrow` (0 red px), `clipped_head` (no arrowhead), `two_targets` (ambiguous) |
| `happy_little_tree_removed_corner` | FAIL | PASS | 1 `removed` region (`22.3 × 30.3 pt`) |
| `proof_two_corners_separated` | FAIL | PASS | 2 separate `removed` corner regions |
| `second_impression_studio_compare_moved_arrow` | FAIL | PASS | `counts: {"picture": 1}` linked to `p2-e2` |
| `second_impression_studio_compare_reordered` | FAIL | PASS | `counts: {"picture": 2}` |
| `studio_micro_changes_decimal_and_checkbox` | FAIL | PASS | 1.8 pt decimal dot (9 px) & 10 pt checkbox (70 px) both `added` |
| `studio_shift_2pt_alignment_and_isolation` | FAIL | PASS | `dx=1.86, dy=1.86 pt`; identical `54,126 -> 0` regions; removed tree isolated (`1` region, `796 px`) |
| `studio_jpeg_recompression_vs_real_and_faint_edits` | FAIL | PASS | JPEG Q85 unchanged `rendering_noise_only=true, picture=0`; JPEG+moved & faint 1.2 pt arrow both `picture=1` |
| `control_wiring_reversed_arrow` | FAIL | PASS | Pinpoint arrowhead regions linked to `p1-e1` |
| `control_matrix_shaded_square` | FAIL | PASS | Separated `removed`+`added`; touching balanced |
| `control_radio_selection` | FAIL | PASS | Option 1 `removed`, Option 2 `added` |
| `control_surrounding_text_only` | PASS | PASS | `counts: {"rewrite": 2}`, `0` picture changes |
| `html_small_status_lamps_and_inline_unlabelled` | FAIL | PASS | Status text preserved, decorative omitted, 2 unlabelled pictures routed |
| `contradictory_lamp_blinded_html_and_docx_detection` | FAIL | PASS | Exact PNG, JPEG re-encode, inline `data:` URI, and DOCX all flagged `review` without altering text |
| `contradictory_lamp_legitimate_reuse_zero_false_positives` | PASS | PASS | All 6 control tables (`deterministic`, 0 conflict warnings) |
| `html_library_status_lamps_audible_and_searchable` | FAIL | PASS | Audible export & search preserve status labels |
| `tiff_tiled_lzw_pixel_exact_and_ocr` | FAIL | PASS | `MAE == 0.0` pixel reconstruction + exact structured OCR on `Predictor=1` & `Predictor=2` |
| `tiff_archival_variants_pixel_exact` | FAIL | PASS | `mm_16bit`, `planar_rgb`, `bilevel_whitezero`, `palette8` all byte-exact (`MAE == 0.0`) |
| `tiff_corrupt_controlled_refusal` | PASS | PASS | Hardened check: `0 < rc < 128`, diagnostic stderr, zero partial outputs |
| `tiff_fax_aspect_and_exact_field_ocr` | FAIL | PASS | `half_row_fax` & `rot90_fax_tiled_lzw` (Orientation=6): aspect `0.694`, exact `["4092", "2026", "1,234.56"]` |
| **Total (`librarian.vision-trial-run.v2`)** | **5 / 23** | **23 / 23** | **Zero crashes, zero accounting failures** |

#### Cycle 2 Timing & Memory Deltas (Linux x86_64 Devbox, Release Binaries)

| Metric | Baseline (`71b0b256`) | Candidate (`f9655db`) | Delta |
| --- | ---: | ---: | ---: |
| Peak child RSS across full 23-check run (`--ocr`) | 374.1 MB | 375.1 MB | **+1.0 MB** |
| Archival two-doc extraction (`veterinary_inside` + `moved`) | 907.9 ms | 936.3 ms | **+28.4 ms** (down from +314.2 ms in Cycle 1 via `try_render_crop`) |
| `parse` annotation arrow PDF (no OCR) | 168.8 ms | 167.0 ms | -1.8 ms |
| `parse` margin-arrow PDF (no OCR) | 166.7 ms | 167.5 ms | +0.8 ms |
| `studio compare` moved arrow (2 pages) | 157.6 ms | 166.8 ms | +9.2 ms |
| `parse` blinded HTML status register | 73.2 ms | 51.5 ms | -21.7 ms |

### 6.4 Peer Coordination & Updated Integration Notes

- Checked open pull requests (`gh pr list -R nampara-ai/librarian --state open`): zero open PRs target `bob-ross/images-and-vision`.
- Checked `origin/main` (`7e26d25`, PRs #132–#134): `crates/librarian-native/src/parse.rs` had 14 lines added on `main` outside line 2387 (clean merge); doc files (`README.md`, `docs/PARSING_FOUNDATION.md`, `docs/RUST_FOUNDATION.md`) touch separate paragraphs.
- **Updated shortest check on the 8 GB Apple M2 Mac mini:**
  ```sh
  python3 tools/bench/vision_trial.py self-test
  python3 tools/bench/vision_trial.py generate --out /tmp/vision-trial-v2
  python3 tools/bench/vision_trial.py run \
    --librarian ./target/release/librarian \
    --library "$LIBRARIAN_TEST_LIBRARY" \
    --specimens /tmp/vision-trial-v2 \
    --out /tmp/vision-trial-v2-mac --ocr
  ```
  Confirm `15/15` examiner self-test pass and `23/23` v2 pass on arm64 macOS within the 8 GB memory budget, plus Root's standard `opendataloader-bench` holdout invariance check.
