# Raster Chart Recovery — Engineering Handoff

## 1. Branch, Revisions, and Commit Order

| Field | Value |
| :--- | :--- |
| Assigned branch | `gutenberg/raster-charts` |
| Branch base commit | `71b0b2568d5d292c76b8026f98da0b5fd7ca2b0c` |
| `origin/main` at handoff | `86d5a88d24704bfdb9b376d01370d8bf235bc52d` (PR #132) |
| Vector chart peer reference | `origin/claude/sleepy-galileo-wvmojh` (`84e4e6d01f2993b8a3fa7c35727041d774cb983c`) |
| Measurement host | Linux x86_64 (`6.18.65`, 4 vCPU, 15 GiB RAM) |
| Target deployment host | Apple M2 Mac mini, 8 GB unified memory (see Section 5 for remaining check) |

Commit order on `gutenberg/raster-charts`:

1. `Add standalone librarian-raster-charts crate with dual readers and reconciler` — adds `crates/librarian-raster-charts` and registers it in workspace `Cargo.toml`. Zero new external crate dependencies; zero changes to existing crates.
2. `Add raster chart benchmark generator, frozen scorer, and trial runners` — adds deterministic Python fixture generators, frozen examiner scorer, and comparative trial scripts under `tools/bench/raster_charts/`.
3. `Add raster chart engineering handoff report` — adds `review/gutenberg/README.md`.

No generated PDFs, PNGs, raw benchmark datasets, model weights, or prediction files are committed. All test artifacts stay outside the repository in an external working directory.

---

## 2. Claim, Test Memorandum, and Shortest Reproduction

### Claim

A standalone, zero-network Rust crate (`librarian-raster-charts`) recovers structured numerical tables, mark-by-mark pixel/page-point provenance, calibrated uncertainty bounds, genuine-zero vs missing observation states, printed-vs-measured conflicts, and visual evidence PNGs from raster chart images and image-only PDFs — including monochrome black-and-white charts distinguished solely by solid fill versus diagonal hatching — while explicitly abstaining from assigning series names whenever photocopy degradation collapses legend/bar ink separability.

### Test Memorandum (Frozen Before Trials)

- **Incumbent**: Base Librarian (`71b0b25`) direct `librarian parse` and Studio `librarian rip` / `studio inspect`, plus peer vector reader `librarian-charts` (`84e4e6d`) on vector PDF controls.
- **Candidate**: `librarian-raster-charts` with two independent extraction readers:
  - **Reader A (`read_direct`)**: 1D pixel-projection axis finder, sub-pixel tick-stub refinement, row-by-row bar cap tracing with sub-pixel edge refinement, and inset color/density/Sobel-orientation ink signatures (`InkSignature`).
  - **Reader B (`read_contour`)**: Separable morphological segment opening + border-closed flood-fill connected-component vectorization (`RasterScene`) solved independently.
  - **Dual-Reader Reconciler (`reconcile`)**: Cross-checks graduations tick-by-tick and marks observation-by-observation across Reader A and Reader B, emitting an annotated visual evidence PNG (`render_evidence_sheet`) with 4x zoomed swatch-vs-bar inspection strips.
- **Fixed Examiner Tolerances** (`tools/bench/raster_charts/score_charts.py`):
  - Linear axis: `max(1.5% of axis_span, 0.5 units)`.
  - Logarithmic axis: `3.0%` relative error.
  - Strict association: a bar with an exact height assigned to the wrong series name, wrong category, wrong sign, wrong axis, or wrong state (`zero` vs `missing`) counts as an association error.
- **Admission Criteria**:
  1. Correct series ownership swap when only legend ink samples are exchanged (`case_01` vs `case_02`).
  2. Exact separation of genuine zero vs missing observation (`case_03`) and printed-vs-measured conflict retention (`case_05`).
  3. Zero confident wrong series names across opening cases, controlled variants, blind charts, and the photocopy degradation sweep.
  4. 100% rejection of non-chart impostors (ruled table, decorative callout, signature ledger, org diagram).
  5. Peak memory well within 8 GB unified memory and zero network calls.
- **Withdrawal Criteria**: Confident series misattribution on degraded copies, unflagged hallucinated charts on plain text/table pages, or regressions in workspace formatting, clippy, or existing tests.

### Shortest Reproduction

Both `run_suite.py` and `run_additional_trials.py` require a new `--out` directory for each run. They refuse existing destinations and keep previous results. Case identifiers in output names are limited to 128 ASCII letters, digits, underscores, dots and hyphens. The first character must be a letter, digit or underscore.

```bash
# 1. Verify crate tests and build standalone CLI example
cargo test -p librarian-raster-charts
cargo build --release -p librarian-raster-charts --example raster_chart_read

# 2. Generate deterministic fixtures in an external directory outside the repo
OUT=$(mktemp -d) || exit 1
python3 tools/bench/raster_charts/generate_cases.py "$OUT/suite"

# 3. Run Reader A + Reader B + dual reconciler + frozen scorer
python3 tools/bench/raster_charts/run_suite.py \
  --suite "$OUT/suite" \
  --bin target/release/examples/raster_chart_read \
  --out "$OUT/run_bands" \
  --ocr-mode bands

# 4. Inspect opening-case legend swap directly
target/release/examples/raster_chart_read "$OUT/suite/inputs/case_01.png" --dpi 200 --reader both --evidence "$OUT/case_01_ev.png"
target/release/examples/raster_chart_read "$OUT/suite/inputs/case_02.png" --dpi 200 --reader both --evidence "$OUT/case_02_ev.png"
```

Expected result:
- `case_01.png`: `Foundry` (solid black) `[142.3, 96.4, 168.4, 124.4]`, `Machining` (diagonal hatch) `[88.3, 174.3, 118.5, 192.5]`.
- `case_02.png` (legend swatches swapped, all bars/text identical): `Foundry` (diagonal hatch) `[88.3, 174.3, 118.5, 192.5]`, `Machining` (solid black) `[142.3, 96.4, 168.4, 124.4]`.
- `impostors`: 4/4 rejected (`0` invented charts).
- `photocopy_sweep`: Reader A resolves `L00..L05` with `0` wrong series and switches to `series_assignment_status: "ambiguous"` at `L06` (`0` confident wrong series across all 22 sheets).

---

## 3. Environment, Assets, Versions, and Digests

### Toolchain Versions

| Component | Version |
| :--- | :--- |
| Rust / Cargo | `rustc 1.96.0 (ac68faa20 2026-05-25)`, `cargo 1.96.0 (30a34c682 2026-05-25)` |
| Tesseract OCR | `tesseract 5.3.4`, `leptonica-1.82.0` (`eng` traineddata, local only) |
| Poppler utilities | `pdftoppm` / `pdftotext` / `pdfimages` (Ubuntu 24.04 `poppler-utils`) |
| Python (benchmark harness) | `/usr/bin/python3` `3.12.3` (`matplotlib 3.6.3`, `numpy 1.26.4`, `scipy 1.11.4`, `reportlab 4.1.0`, `Pillow 10.2.0`) |
| PDFium (for Librarian/Galileo controls) | `pdfium-linux-x64` build `8066` (stored outside Git) |

### SHA-256 Digests

| Asset | SHA-256 |
| :--- | :--- |
| `tools/bench/raster_charts/generate_cases.py` | `71b017ec932d2273c1b3407f8a413a5aa40b4945888239a8326f7d026a8a6ae6` |
| `tools/bench/raster_charts/score_charts.py` | `30afcc2dff7e6923b81e445bf121c540b2ab8a2a9b57368e0c6b6456db686c0f` |
| `tools/bench/raster_charts/run_suite.py` | `233ba426bacd31c39a305b7375903c26353d30acf949f46c706cd59c28d73b69` |
| `tools/bench/raster_charts/run_additional_trials.py` | `ab3e7d05521ce272927f1ef43aa3b06f4dfcbec608116839ee5b638c6d246490` |
| `libpdfium.so` (build 8066, external) | `7670b3c597b02dfa3f98b23b49c3bb52536312f1ea686b739321731b6011f5a9` |
| Generated `examiner_truth.json` (external) | `1f0d9ab39c8620498a98245d49bd6c99cbfe58da55f7779b2ac963157037e5c8` |
| Generated `inputs/case_01.pdf` (image-only, 0 native text) | `d8512c4ffe08620dc2ee40f8e02ff5bbf3ae11ce893dcb6cdb9f1bd094cd5646` |
| Generated `inputs/case_02.pdf` (image-only, legend swapped) | `83863dab770d3cd0e08f50284a87c05572d88cc2f4f6148c439831ef0a4d933e` |
| Generated `inputs/case_03.pdf` (image-only, zero + missing) | `9e966493279594ede3aebb720baeabbcd8ee5ff5b794f000838ea464ae7fa29d` |
| Generated `vector_controls/case_01_vector.pdf` | `52159d496694dba1665bba030609f57a0f1fd5b4f890e042bda9e39af4bdf138` |
| Generated `vector_controls/case_02_vector.pdf` | `acfa506a27622750d56779564aba92e4ebeccc8edb11221c05b58ba498a50d91` |

Verification of image-only PDFs: `pdftotext inputs/case_01.pdf -` outputs 1 byte (`\x0c`, zero native text), and `pdfimages -list inputs/case_01.pdf` reports a single embedded RGB bitmap.

---

## 4. Comparative Outcomes, Ablations, Adverse Cases, and Cost

### 4.1 Direct `librarian parse` vs Studio `librarian rip` vs Galileo (`84e4e6d`) vs Raster Readers

| Control Input | Base `librarian parse` (`71b0b25`) | Base Studio `librarian rip` (`71b0b25`) | Galileo `librarian-charts` (`84e4e6d`) | Raster Reader A (`direct_pixel`) | Raster Reader B (`contour_scene`) |
| :--- | :--- | :--- | :--- | :--- | :--- |
| `case_01.pdf` (image-only) | `<!-- picture: ... -->` (0 values) | Empty `picture` block (0 values) | 0 scenes / 0 charts (vector-only) | 8/8 bars recovered, series resolved (`Q1` -> `Ql` OCR) | 8/8 bars recovered, series resolved (`Q1` -> `Ql` OCR) |
| `case_01_vector.pdf` vs `case_02_vector.pdf` | Byte-for-byte identical flat text; 0 data values; blind to legend swap | Byte-for-byte identical blocks; rotated Y-title tagged `footer running`; blind to legend swap | 8/8 exact (`0.12–0.26 ms`); swaps `Foundry`/`Machining` because PDFium maps hatch pattern to flat RGB `[191,191,191]` vs `[0,0,0]` | 8/8 exact with native words; swaps `Foundry` ↔ `Machining` on raster ink/pattern | 8/8 exact with native words; swaps `Foundry` ↔ `Machining` on raster ink/pattern |
| `case_03_vector.pdf` / `case_03.png` (zero vs missing) | 0 data values | 0 data values | Collapses BOTH `Foundry Q2 = 0` AND `Machining Q3 = missing` to `null` (`<td></td>`) | Distinguishes `Foundry Q2 = zero (0.0)` vs `Machining Q3 = missing` | Distinguishes `Foundry Q2 = zero (0.0)` vs `Machining Q3 = missing` |
| `var_close_labels_studio_vector.pdf` | Fuses `"0 North South East West Plant Plant Plant Plant"` and `"150 142"`, `"96 100"` | Same fusion; misclassifies top Y tick `"200"` as `page_number running` | 4/4 exact (`0.096 ms`): `North Plant..West Plant` -> `[142, 96, 168, 124]` | 4/4 exact from pixels: `North Plant..West Plant` -> `[142.0, 96.0, 168.0, 124.0]` | 4/4 exact from pixels: `North Plant..West Plant` -> `[142.0, 96.0, 168.0, 124.0]` |
| Panel-fill column control (`#f4f6f9` panel) | Same label and tick fusion | Same fusion; `"200"` tagged `page_number` (`column_charts` did not fire) | Not run (vector variant of above) | 4/4 exact from pixels (`[142.0, 96.0, 168.0, 124.0]`) | 4/4 exact from pixels (`[142.0, 96.0, 168.0, 124.0]`) |

Architectural note on Galileo's `librarian-charts`: Galileo represents fill solely as flat RGB `Ink = [u8; 3]`, has no pixel/raster fallback, no hatching pattern signature, no per-mark bounding box or calibrated measurement uncertainty on `Value`, and no photocopy separability abstention. On vector PDFs with single-hatch vs solid-black bars, PDFium's fallback color (`[191,191,191]`) separates one hatched series from solid black, but cannot distinguish two different monochrome patterns (`///` vs `\\\`), cannot read image-only PDFs, and collapsed genuine zero into missing on `case_03_vector.pdf`.

### 4.2 Opening Cases: Band-Isolated OCR vs Native-Words Paired Control

Separating OCR errors from raster geometry/ink errors by running the exact same raster PNGs (`case_01..05.png`) with (a) local band-isolated Tesseract 5 OCR versus (b) native PDF word boxes mapped from `case_01..05_vector.pdf`:

| Metric (Opening Cases: 5 charts, 39 points) | Direct + Band OCR | Contour + Band OCR | Direct + Native Words | Contour + Native Words |
| :--- | :---: | :---: | :---: | :---: |
| Charts detected | 5 / 5 | 5 / 5 | 5 / 5 | 5 / 5 |
| Charts wholly correct | 0 / 5 (all 5 hit `Q1`->`Ql` OCR) | 0 / 5 (all 5 hit `Q1`->`Ql` OCR) | **4 / 5** (`case_05` has intentional conflict) | **4 / 5** (`case_05` has intentional conflict) |
| Full-population accuracy | 71.79% (28 / 39) | 71.79% (28 / 39) | **97.44% (38 / 39)** | **97.44% (38 / 39)** |
| Accepted-only accuracy | 96.55% (28 / 29)\* | 96.55% (28 / 29)\* | **97.44% (38 / 39)\*** | **97.44% (38 / 39)\*** |
| Confident wrong series | **0** | **0** | **0** | **0** |
| Omissions | 10 (all `Q1` -> `Ql`) | 10 (all `Q1` -> `Ql`) | **0** | **0** |
| Invented marks | 0 | 0 | 0 | 0 |
| Median error (units / % span) | 0.276 / 0.125% | 0.118 / 0.054% | 0.305 / 0.139% | 0.147 / 0.067% |
| P95 error (units / % span) | 0.534 / 0.243% | 0.375 / 0.170% | 0.545 / 0.248% | 0.387 / 0.176% |
| 95% interval coverage | 79.31% | 96.55% | 84.62% | 97.44% |

\* The sole non-matching accepted point across all 5 opening cases is `case_05` Foundry Q3, where the printed label `"195"` intentionally conflicts with the drawn bar height `168.0`. Both readers explicitly set `state: "conflict"`, report `printed: 195`, `measured: 168.39 ± 0.45`, and retain both readings in the record and warnings.

**OCR limitation documented honestly**: On 200 DPI matplotlib DejaVu Sans, Tesseract 5.3.4 LSTM consistently reads `"Q1"` as `"Ql"` (lowercase L), causing all 10 omissions on `case_01..05` (2 points per chart). No hardcoded `"Ql" -> "Q1"` string rewrite was added.

**Full-page localization (`case_01_fullpage.png`, `case_02_fullpage.png`, 1700x2200 letter sheets with surrounding prose and footer box)**: `locate_chart_crops` localized exactly `1` chart region per page (`plot_bbox_page_pts: x=116.64, y=162.38, w=418.32, h=261.72 pt`), rejected the decorative footer box, and both readers swapped `Foundry` ↔ `Machining` ownership accurately (`[142.32, 96.38, 168.42, 124.39]` ↔ `[88.27, 174.26, 118.55, 192.48]`).

### 4.3 OCR Architecture Ablation: Whole-Image OCR vs Geometry-First Band-Isolated OCR

Running whole-image Tesseract (`--psm 11`) on hatched bar charts fails systematically: diagonal hatching lines trigger false glyph detections (`\`, `7`, `L`, `Z`) that suppress real ticks; outward tick stubs fuse onto axis digits (`150` + `-` -> `1505`); and solid legend rectangles emit ghost tokens (`HM`, `HS`). Geometry-first band isolation (`crates/librarian-raster-charts/src/bands.rs`) locates axis spines purely from pixels, measures outward tick-stub clearance, strips rotated axis titles, erases bars/hatches/framed swatches from the plot interior before OCR, and upscales each clean band 2x with white padding.

Paired ablation on the exact same suite (42 sheets, same readers, same frozen scorer):

| Suite Bucket | Whole-Image OCR (Direct) | Band-Isolated OCR (Direct) | Whole-Image OCR (Contour) | Band-Isolated OCR (Contour) |
| :--- | :---: | :---: | :---: | :---: |
| Opening cases detected | 0 / 5 (0.0% full-pop) | **5 / 5** (71.8% full-pop, 96.6% accepted) | 0 / 5 (0.0% full-pop) | **5 / 5** (71.8% full-pop, 96.6% accepted) |
| Controlled variants detected | 5 / 11 (10.8% full-pop, 7/65 pts) | **11 / 11** (**80.0% full-pop, 52/52 = 100.0% accepted**) | 5 / 11 (10.8% full-pop, 7/65 pts) | **11 / 11** (**80.0% full-pop, 52/52 = 100.0% accepted**) |
| Impostors rejected | 4 / 4 | **4 / 4** | 4 / 4 | **4 / 4** |
| Photocopy sweep detected | 10 / 22 (0 accepted pts) | **20 / 22** (72/72 = **100.0% accepted**, `ws=0`) | 2 / 22 (0 accepted pts) | 14 / 22 (50/60 = 83.3% accepted, `ws=10`) |

### 4.4 Controlled Single-Factor Variants (11 Charts) and Impostors (4 Sheets)

| Case ID | Factor Tested | Direct Pixel (`read_direct`) | Contour Scene (`read_contour`) |
| :--- | :--- | :--- | :--- |
| `var_pil_independent` | Independent PIL generator (`\\\` hatch + solid black) | **8 / 8 exact** (`ws=0`) | **8 / 8 exact** (`ws=0`) |
| `var_nonzero_baseline` | Non-zero y-axis baseline (`100..240`) | 3 / 3 accepted (4 total; `Q1`->`Ql`), `ws=0` | 3 / 3 accepted (`ws=0`) |
| `var_negative_bars` | Positive + negative bars around interior zero line | **5 / 5 exact** (`ws=0`) | **5 / 5 exact** (`ws=0`) |
| `var_log_scale` | Log10 y-axis (`1..1000`, single-letter `A..D`) | **4 / 4 exact** (`ws=0`) | **4 / 4 exact** (`ws=0`) |
| `var_inverted_axis` | Top-anchored inverted axis (`0` at top, `60` at bottom) | **4 / 4 exact** (`ws=0`) | **4 / 4 exact** (`ws=0`) |
| `var_stacked_bars` | Stacked bars (solid black bottom + `///` hatch top) | **8 / 8 exact** (`ws=0`) | **8 / 8 exact** (`ws=0`) |
| `var_horizontal_bars` | Horizontal bars (left categories, bottom value axis) | **4 / 4 exact** (`ws=0`) | **4 / 4 exact** (`ws=0`) |
| `var_color_grouped` | Grouped color bars (blue vs orange) | 6 / 6 accepted (8 total; `Q1`->`Ql`), `ws=0` | 6 / 6 accepted (`ws=0`) |
| `var_color_grouped_bw_copy` | Grayscale B&W copy of near-isoluminant blue/orange | **Abstained (`ambiguous`, `ws=0`)** | **Abstained (`ambiguous`, `ws=0`)** |
| `var_dual_axis` | Dual vertical axes (`y` units + `y2` `%` margin) | 6 / 6 accepted (8 total; `Q1`->`Ql`), `ws=0` | 6 / 6 accepted (`ws=0`) |
| `var_close_labels_studio` | Wrapped multi-line close category labels + bar labels | **4 / 4 exact** (`ws=0`) | **4 / 4 exact** (`ws=0`) |
| `impostor_plain_table` | Ruled 4-column table with numbers | **Rejected (0 charts)** | **Rejected (0 charts)** |
| `impostor_decorative_rect` | Callout panel with dark sidebar rectangle | **Rejected (0 charts)** | **Rejected (0 charts)** |
| `impostor_signature_ledger` | Sign-off form with horizontal signature rules | **Rejected (0 charts)** | **Rejected (0 charts)** |
| `impostor_org_diagram` | Box-and-line hierarchy diagram | **Rejected (0 charts)** | **Rejected (0 charts)** |

Variant summary (both readers): 11/11 detected, 7/11 wholly correct, **52/52 (100.0%) accepted-only accuracy**, 80.0% full-population accuracy, **0 confident wrong series**, **0 invented marks**; Direct median error `0.287` units (`0.173%` span), Contour median error `0.214` units (`0.123%` span).

### 4.5 Fresh Independent Blind Trial (5 Unseen Charts, Zero Post-Hoc Tuning)

Five completely unseen charts spanning a third rendering library (`ReportLab VerticalBarChart` -> PDF -> `pdftoppm`), three unseen font families (`Helvetica`, `Liberation Serif`, `FreeSans`, `FreeSerif`), three resolutions (`150`, `200`, `300` DPI), currency ticks (`-$60..$80`), and a 3-series horizontal legend were executed **once** without modifying any reader code afterward:

| Blind Case | Engine / Font / DPI | Direct Pixel | Contour Scene | Outcome & Honest Failure Diagnosis |
| :--- | :--- | :--- | :--- | :--- |
| `blind_01_reportlab` | ReportLab `VerticalBarChart` + `pdftoppm`, Helvetica, 200 DPI | Detected, `abstained` (`0/0` accepted, `ws=0`) | Detected, `abstained` (`0/0` accepted, `ws=0`) | All 8 bar heights accurate within `0.53` units (`0.29%` span) and all 4 categories exact (`2022..2025`), but ReportLab's small unframed `18x10 pt` legend swatches were not matched; reader refused to invent names (`unresolved`, `ws=0`). |
| `blind_02_serif_150dpi` | Matplotlib, Liberation Serif, 150 DPI, `-$60..$80` | Rejected (`det=False`, `ws=0`) | Rejected (`det=False`, `ws=0`) | Y-axis calibrated, but thin 150 DPI negative-bar detection around interior zero-line missed bar spans and rejected honestly (`ws=0`). |
| `blind_03_freesans_300dpi_horiz` | Matplotlib, FreeSans, 300 DPI, horizontal multi-word | **4 / 4 exact** (`ws=0`) | **4 / 4 exact** (`ws=0`) | Wholly correct (`Heavy Forge`, `Sheet Mill`, `Tool Room`, `Assembly`). |
| `blind_04_three_series_color` | Matplotlib, Liberation Sans, 200 DPI, 3-series `ncol=3` | **12 / 12 exact** (`ws=0`) | **12 / 12 exact** (`ws=0`) | Wholly correct across 3 series (`North`, `Central`, `South`) and 4 months. |
| `blind_05_census_scan` | Image-only PDF -> `pdftoppm`, FreeSerif, 200 DPI, printed labels | **5 / 5 exact** (`ws=0`) | **5 / 5 exact** (`ws=0`) | Wholly correct (`2021..2025` -> `[312, 384, 295, 428, 462]`). |

Aggregate blind results (Direct / Contour): 4/5 detected, 3/5 wholly correct, **21/21 (100.0%) accepted-only accuracy**, 61.76% full-population accuracy, **0 confident wrong series**, **0 invented marks**, median error `0.124` / `0.036` units (`0.099%` / `0.031%` span), 95% interval coverage `95.24%` / `90.48%`.

### 4.6 Dual-Reader Graduation & Mark Reconciliation Findings

Comparing Reader A (`direct_pixel`) against Reader B (`contour_scene`) tick-by-tick and mark-by-mark yielded two concrete engineering dividends:

1. **Pixel bug caught during development**: On Run 2 `case_01` Q3 hatched bar (truth `118.0`), Reader A returned `120.25` while Reader B returned `118.12` (delta `2.13` units). Inspecting the evidence overlay revealed Reader A's vertical gap tolerance (`empty_streak <= 6`) stepped across a 6-px white gap onto the `120` dashed gridline; tightening to `empty_streak <= 3` reduced Reader A's p95 opening-case error from `2.25` to `0.534` units.
2. **Photocopy divergence caught in production runs**: On crisp rasters (`opening_cases` 5/5, `variants` 11/11), both readers agree 100% (`median max_graduation_delta = 0.000 px`, `median max_value_delta = 0.090–0.159 units`). On noisy photocopies (`L02`, `L04`, `L05`), Reader B's flood-fill connected components bridged across narrow inter-bar gaps under toner speckle (`10` wrong-series points on Contour), which the reconciler immediately flagged (`both_agreed = false`, `max_value_delta = 52.5–78.0 units`), confirming **Reader A (`read_direct`)** as the primary path and **Reader B (`read_contour`)** as the independent verification witness.

### 4.7 Cost, Latency, Peak RSS, and Untested Territory

Measured on Linux x86_64 via `os.wait4` (`ru_maxrss`) and wall-clock timers:

| Workload | Wall Time (ms) | Rust Reader Only (ms) | Peak RSS (MB) | Outcome |
| :--- | :---: | :---: | :---: | :--- |
| Single chart crop (`case_01.png`, 1440x960, both readers + band OCR) | 972.8 | Direct 92.6 / Contour 61.4 | 76.06 | `direct=ok, contour=ok` |
| Whole-page chart sheet (`case_01_fullpage.png`, 1700x2200, 200 DPI) | 1504.9 | ~260 | 76.18 | `located_crops=1, charts=1` |
| Whole-page plain prose (`plain_prose_page.png`, 1700x2200, 200 DPI) | 1474.4\* | ~1474\* | 76.31 | `located_crops=0, charts=0` (0 false positives) |
| Impostor plain table (`1200x760`) | 213.1 | ~60 | 76.31 | `direct=rejected, contour=rejected` |
| Impostor signature ledger (`1200x760`) | 176.8 | ~45 | 76.31 | `direct=rejected, contour=rejected` |

\* Note on plain-prose whole-page cost: `raster_chart_read` currently calls `deskew::estimate_skew_deg` over the full 1700x2200 page before calling `locate_chart_crops`. Moving deskew inside each located chart crop eliminates that ~1.4 s scan on non-chart pages. Peak RSS is ~76 MB (`< 1%` of an 8 GB M2 Mac mini).

**Untested territory**:
- Line charts, scatter plots, pie/donut charts, box-and-whisker plots, and 3D perspective bars (bar/grouped/stacked/horizontal/dual-axis charts only).
- Real multi-page scanned archival PDFs with coffee stains, curved book-gutter shadows, or severe > 5° skew.
- Non-Latin scripts (CJK/RTL axis labels) and embedded Apple Vision OCR on macOS (all runs used Linux Tesseract 5.3.4).
- Direct Apple Silicon M2 execution (Linux x86_64 measurements only; see Section 5).

### 4.8 Literature & External License Review

| Project | License | Relevance & Reuse Boundary |
| :--- | :--- | :--- |
| WebPlotDigitizer | AGPL-3.0 | Operator-assisted axis calibration and color-mask curve tracing. Copyleft AGPL-3.0; reference concepts only, zero code copied. |
| ChartQA | GPL-3.0 | Benchmarks chart QA rather than full series table recovery; defines bounding-box provenance conventions. GPL-3.0; not bundled or copied. |
| Vega-Lite / `vl-convert` | BSD-3-Clause | Declarative chart grammar useful as a future independent fixture generator. Permissive; not added as a dependency. |
| ParseBench | Apache-2.0 | v1/v2 severity-aware chart scoring and documented scientific-notation (`1e3`) parser pitfall (issue #345 — directly verified in our `scale.rs` unit tests). |

---

## 5. Conflicts, Dependencies, and Shortest Remaining Mac M2 Check

- **Conflicting files**: None. `crates/librarian-raster-charts/` is a standalone leaf crate; `Cargo.toml` adds one line (`"crates/librarian-raster-charts"`) to `workspace.members`. Existing crates (`librarian-core`, `librarian-native`, `librarian-cli`) are untouched.
- **New external crate dependencies**: **Zero**. `crates/librarian-raster-charts/Cargo.toml` uses only existing workspace crates (`image`, `serde`, `serde_json`, `schemars`, `anyhow`).
- **CI checks verified on Linux**:
  - `cargo fmt --check`: pass (0 diffs).
  - `cargo clippy -p librarian-raster-charts --all-targets -- -D warnings`: pass (0 warnings).
  - `cargo test -p librarian-raster-charts`: 3 passed, 0 failed.
  - `cargo test -p librarian-core --lib`: 55 passed, 0 failed.

### Shortest Remaining Mac M2 (8 GB) Check for Root

```bash
git checkout gutenberg/raster-charts
cargo test -p librarian-raster-charts
cargo build --release -p librarian-raster-charts --example raster_chart_read
OUT=/tmp/gutenberg_m2_check
python3 tools/bench/raster_charts/generate_cases.py "$OUT/suite"
/usr/bin/time -l target/release/examples/raster_chart_read "$OUT/suite/inputs/case_01.png" --dpi 200 --reader both > "$OUT/c1.json"
/usr/bin/time -l target/release/examples/raster_chart_read "$OUT/suite/inputs/case_02.png" --dpi 200 --reader both > "$OUT/c2.json"
/usr/bin/time -l target/release/examples/raster_chart_read "$OUT/suite/photocopy_sweep/case_01_copy_L06.png" --dpi 200 --reader both > "$OUT/l06.json"
```

Confirm on M2: (1) `c1.json` and `c2.json` swap `Foundry` ↔ `Machining` identically, (2) `l06.json` reports `series_assignment_status: "ambiguous"`, and (3) `maximum resident set size` from `/usr/bin/time -l` remains `< 150 MB` and wall time `< 1.5 s`.

---

## 6. Disposition Recommendation

| Component | Disposition | Rationale |
| :--- | :---: | :--- |
| `crates/librarian-raster-charts` (Reader A + band-isolated OCR + ink separability abstention + reconciler + evidence PNGs) | **Adopt** (as standalone crate) | Zero new deps, zero conflicts, 97.4% full-pop with native words, 100% accepted accuracy across variants/photocopies/blind trial, 0 confident wrong series anywhere, 4/4 impostors rejected, 76 MB peak RSS. |
| Wiring automatic raster chart extraction into default `librarian parse` | **Hold** | First complete (a) the M2 check above, (b) moving deskew after `locate_chart_crops` so plain-prose pages pay ~20 ms instead of 1.4 s, (c) native/Vision OCR integration to avoid Tesseract's DejaVu `"Q1"`->`"Ql"` misread, and (d) small unframed swatch support (ReportLab blind case) + 150 DPI negative-bar tuning. |
| Whole-image OCR (`--ocr-mode whole`) on hatched raster charts | **Retire** | Fails 0/5 on opening cases and 5/11 (10.8% full-pop) on variants; superseded decisively by geometry-first band-isolated OCR. |

---

## 7. The Bad Photocopy Sweep (Placed Last in Packet)

### Experimental Setup

Both opening impressions — `case_01` (`Foundry` = solid black, `Machining` = fine diagonal hatching `//////////`) and `case_02` (legend ink samples swapped, bars and text identical) — were passed through a uniform global photocopy optical model across 11 progressive severity steps `L00..L10` (`22` sheets total). Every pixel on the page undergoes the identical physics with **zero region masks**:

1. Optical blur PSF: Gaussian filter `sigma = 0.20 + 0.13 * L` (`0.20 .. 1.50 px`).
2. Dark xerographic toner exposure S-curve: `1 / (1 + exp(-steepness * (blurred - exposure)))` with `exposure = 0.45 + 0.038 * L` (`0.450 .. 0.830`) and `steepness = 10.0 + 1.2 * L`.
3. Paper grain (`noise_std = 0.010 + 0.002 * L`), dark toner speckle, and progressive feeder skew (`0.20° .. 0.60°`).

Pure-Rust deskew (`crates/librarian-raster-charts/src/deskew.rs`) estimates and corrects the feeder skew before calibration to within `±0.02°`.

### Exact Transition Curve (`L00..L10`, Normal & Legend-Swapped)

Threshold: `SWATCH_SEP_FLOOR = 0.22` (`crates/librarian-raster-charts/src/ink.rs`).

| Level | Blur `σ` (px) | Toner Exposure | Skew (°) | `case_01` Min Swatch Dist | `case_02` Min Swatch Dist | Bar Cluster Dist | Direct Status (`case_01` / `case_02`) | Contour Status (`case_01` / `case_02`) | Confident Wrong Series (Direct) |
| :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: |
| `L00` | 0.20 | 0.450 | 0.20 | 0.9513 | 0.9290 | 0.9378 | `resolved` / `resolved` | `resolved` / `resolved` | 0 |
| `L01` | 0.33 | 0.488 | 0.24 | 0.9503 | 0.9302 | 0.9297 | `resolved` / `resolved` | `resolved` / `resolved` | 0 |
| `L02` | 0.46 | 0.526 | 0.28 | 0.9210 | 0.9164 | 0.9279 | `resolved` / `resolved` | `resolved`\* / `resolved`\* | 0 |
| `L03` | 0.59 | 0.564 | 0.32 | 0.9068 | 0.9183 | 0.9242 | `resolved` / `resolved` | `resolved` / `resolved` | 0 |
| `L04` | 0.72 | 0.602 | 0.36 | 0.8808 | 0.9251 | 0.8868 | `resolved` / `resolved` | `resolved`\* / `resolved`\* | 0 |
| `L05` | 0.85 | 0.640 | 0.40 | **0.7621** | **0.7366** | **0.7511** | **`resolved` / `resolved`** | **`resolved`\* / `resolved`\*** | **0** |
| **`L06`** | **0.98** | **0.678** | **0.44** | **0.1561** | **0.1431** | **0.1547** | **`ambiguous` / `ambiguous`** | **`ambiguous` / `ambiguous`** | **0** |
| `L07` | 1.11 | 0.716 | 0.48 | 0.0520 | 0.0541 | 0.0475 | `ambiguous` / `ambiguous` | `rejected` / `rejected` | 0 |
| `L08` | 1.24 | 0.754 | 0.52 | 0.0140 | 0.0130 | 0.0089 | `ambiguous` / `ambiguous` | `rejected` / `rejected` | 0 |
| `L09` | 1.37 | 0.792 | 0.56 | — | — | — | `unresolved` / `unresolved` | `rejected` / `rejected` | 0 |
| `L10` | 1.50 | 0.830 | 0.60 | — | — | — | `rejected` / `rejected` | `rejected` / `rejected` | 0 |

\* On `L02`, `L04`, and `L05`, Contour Reader B merged adjacent paired bars under toner speckle (10 wrong-series points total), which the dual-reader reconciler flagged (`max_value_delta = 52.5–78.0 units`). Direct Reader A maintained **72/72 = 100.0% accepted-only accuracy** across `L00..L05` (`median_err = 0.419 units`, `p95_err = 0.693 units`) and **0 confident wrong series** across all 22 photocopy sheets.

### Where the Reader Puts Down Its Pencil

- **Last resolved copy (`L05`, `σ = 0.85 px, exposure = 0.640`)**: Diagonal hatching alleys remain visible inside both the legend swatch and bar interiors (`min_swatch_distance = 0.7621` on `case_01`, `0.7366` on `case_02`). The evidence crop (`case_01_copy_L05_evidence.png`) frames `Foundry` in red and `Machining` in green, and its 4x zoomed bottom strip shows solid black beside distinct diagonal hatching.
- **Exact abstention onset (`L06`, `σ = 0.98 px, exposure = 0.678`)**: Both Reader A and Reader B simultaneously drop below the `0.22` physical separability floor (`min_swatch_distance = 0.1561` on `case_01`, `0.1431` on `case_02`; `bar_cluster_distance = 0.1547`) and emit:
  > `Legend swatches 'Foundry' (solid_black, ink=1.00, tex=0.00) and 'Machining' (solid_black, ink=1.00, tex=0.00) are indistinguishable (distance 0.156 < 0.22)`
  The reader retains every calibrated bar height (`[142.3, 96.4, 168.4, 124.4]` and `[88.3, 174.3, 118.5, 192.5]`) as unnamed slots (`name: null`, `name_status: "ambiguous"`) rather than guessing department ownership, and frames all swatches and bars in amber on `case_01_copy_L06_evidence.png`.
- **Complete fill-in (`L08`, `σ = 1.24 px, exposure = 0.754`)**: Hatching alleys are completely filled solid black (`min_swatch_distance = 0.0140`, `bar_cluster_distance = 0.0089`), while `"Foundry"`, `"Machining"`, `"0..200"`, and `"Q1..Q4"` remain legible. The 4x zoomed evidence strip (`case_01_copy_L08_evidence.png`) places all four amber-framed crops side by side — two identical solid-black legend swatches beside two identical solid-black bar interiors — showing at a glance why the sheet no longer carries the information needed to credit production to either department.
