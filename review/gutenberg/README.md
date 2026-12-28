# Raster Chart Recovery — Engineering Handoff

## 1. Branch, Revisions, and Commit Order

| Field | Value |
| :--- | :--- |
| Assigned branch | `gutenberg/raster-charts` |
| Branch base commit | `71b0b2568d5d292c76b8026f98da0b5fd7ca2b0c` |
| `origin/main` at handoff | `86d5a88d24704bfdb9b376d01370d8bf235bc52d` (PR #132) |
| Vector chart peer reference | `origin/claude/sleepy-galileo-wvmojh` (`84e4e6d01f2993b8a3fa7c35727041d774cb983c`) |
| Peer PR reviewed and incorporated | PR #135 (`review/chart-output-isolation`, output directory isolation + methodological scoring feedback) |
| Measurement host | Linux x86_64 (`6.18.65`, 4 vCPU, 15 GiB RAM) |
| Target deployment host | Apple M2 Mac mini, 8 GB unified memory (see Section 5 for remaining check) |

Commit history on `gutenberg/raster-charts`:

1. `0972cfe` — Initial standalone `crates/librarian-raster-charts` crate with dual readers, ink separability, band-isolated OCR, deskew, reconciler, and evidence PNG renderer (zero new external crate dependencies; zero changes to existing crates).
2. `300a59f` — Deterministic benchmark generator, frozen scorer, and trial runners under `tools/bench/raster_charts/`.
3. `e0b3a01` — Milestone 1 handoff report (`review/gutenberg/README.md`).
4. Milestone 2 crate upgrades — pixel-only whole-page pre-filtering (`20.5x` plain-prose speedup), currency-signed ticks (`-$60`, `($20)`), right-side/external/framed/year legend discovery, sequential-axis OCR normalization, hardened Contour Reader B (`0` wrong series across all 22 photocopy sheets), opposing monochrome hatching (`////` vs `\\\\`), frameless gridline plots, touching grouped-bar splitting, scan-grain OCR whitening + axis-tick PSM-6 fallback, raster line charts (`line_reader.rs` with slope-tracking dash occupancy and dash-gap interpolation), `--no-texture` ablation switch, and answer-key-free dual-reader self-adjudication + stage-independence audit in `reconcile.rs`.
5. Milestone 2 benchmark & scoring upgrades — adopts Root's PR #135 `trial_output.py` output isolation across all runners (fixing the `sys.path.insert` import ordering before `from trial_output import ...` and removing all `shutil.rmtree` calls), upgrades `score_charts.py` to report raw measured geometry (`measured_number`) separately from printed-label readings (`number`) and report `unmatched_targets` and `extra_predictions` independently, adds the expanded capability stress suite + sealed `Blind v2` harness (`run_expanded_and_blind_v2.py`), and adds the 6-dataset unrelated published-data scanned texture ablation (`run_public_scanned_ablation.py`).
6. Updated handoff report (`review/gutenberg/README.md`) reflecting frozen Run 11 results, sealed `Blind v2` results, and texture ablation findings.

No generated PDFs, PNGs, raw benchmark datasets, model weights, or prediction files are committed. All test artifacts stay outside the repository in fresh isolated directories.

---

## 2. Claim, Test Memorandum, and Shortest Reproduction

### Claim

A standalone, zero-network Rust crate (`librarian-raster-charts`) recovers structured numerical tables, mark-by-mark pixel/page-point provenance, calibrated uncertainty bounds, genuine-zero vs missing observation states, printed-vs-measured conflicts, and visual evidence PNGs from raster bar and line chart images and image-only PDFs — including monochrome black-and-white charts distinguished solely by solid fill, diagonal/opposing hatching (`////` vs `\\\\`), or solid-vs-dashed strokes — while explicitly abstaining from assigning series names whenever photocopy or B&W degradation collapses legend/bar ink separability.

### Test Memorandum

- **Incumbent**: Base Librarian (`71b0b25`) direct `librarian parse` and Studio `librarian rip` / `studio inspect`, plus peer vector reader `librarian-charts` (`84e4e6d`) on vector PDF controls.
- **Candidate**: `librarian-raster-charts` with two extraction paths and an answer-key-free reconciler:
  - **Reader A (`read_direct`)**: 1D pixel-projection axis finder (framed and frameless gridline plots), sub-pixel tick-stub refinement, baseline-anchored bar tracing with touching-bar and stacked-segment splitting, raster line recovery (`line_reader.rs`), and inset color/density/Sobel-orientation ink signatures (`InkSignature`).
  - **Reader B (`read_contour`)**: Separable morphological segment opening + border-closed flood-fill connected-component vectorization (`RasterScene`) with independent column-height bar segmentation and touching-bar splitting.
  - **Dual-Reader Reconciler (`reconcile`)**: Cross-checks graduations tick-by-tick and marks observation-by-observation across Reader A and Reader B, records an explicit stage-independence audit (`independence.independent_stages` vs `independence.shared_stages`), scores intrinsic geometric quality without an answer key (`score_intrinsic_quality`, enforcing a conservative abstention veto), and emits an annotated visual evidence PNG (`render_evidence_sheet`) with 4x zoomed swatch-vs-bar inspection strips.
- **Explicit Stage-Independence Disclosure** (addressing PR #135 review):
  - *Independent between Reader A and Reader B*: axis spine detection, tick/gridline cross-check, bar segmentation (1D occupancy profiles vs morphological flood-fill connected components), touching-bar splitting, and bar height measurement.
  - *Shared between Reader A and Reader B*: OCR word extraction (`bands.rs`), legend swatch discovery (`discover_legend`), ink-to-legend matching (`match_series_to_legend_with_texture`), bar table assembly (`assemble_bar_chart`), and line curve tracing (`recover_line_chart`). Dual agreement therefore independently verifies geometric axis and bar recovery, but does not independently verify OCR words, legend discovery, or line tracing.
- **Fixed Examiner Tolerances** (`tools/bench/raster_charts/score_charts.py`):
  - Linear axis: `max(1.5% of axis_span, 0.5 units)`.
  - Logarithmic axis: `3.0%` relative error.
  - Strict association: a mark with an exact height assigned to the wrong series name, wrong category, wrong sign, wrong axis, or wrong state (`zero` vs `missing`) counts as an association error.
  - Raw geometry separation (PR #135): `score_charts.py` scores raw pixel geometry (`measured_number`) independently of final reported values (`number`, which copies corroborating printed data labels when present) and counts `unmatched_targets` and `extra_predictions` separately by exact `(series, category)` slot so omissions and extra predictions never cancel.
- **Admission Criteria**:
  1. Correct series ownership swap when only legend ink samples are exchanged (`case_01` vs `case_02`).
  2. Exact separation of genuine zero vs missing observation (`case_03`) and printed-vs-measured conflict retention (`case_05`).
  3. Zero confident wrong series names on degraded photocopies and isoluminant B&W copies.
  4. 100% rejection of non-chart impostors (8/8 across canonical and harder stress impostors).
  5. Peak memory well within 8 GB unified memory, low non-chart page overhead, and zero network calls.

### Shortest Reproduction

All benchmark runners (`run_suite.py`, `run_additional_trials.py`, `run_expanded_and_blind_v2.py`, `run_public_scanned_ablation.py`) require a fresh `--out` directory via `trial_output.new_output` (`mkdir(mode=0o700)`), refusing existing directories so earlier trial outputs are never deleted or overwritten. Case identifiers embedded in output filenames are restricted by `trial_output.case_id` to 128 ASCII letters, digits, underscores, dots, and hyphens starting with a letter, digit, or underscore.

```bash
# 1. Verify crate tests, clippy, and build standalone CLI example
cargo test -p librarian-raster-charts
cargo clippy -p librarian-raster-charts --all-targets -- -D warnings
cargo build --release -p librarian-raster-charts --example raster_chart_read

# 2. Generate deterministic fixtures in a fresh external directory outside the repo
OUT=$(mktemp -d) || exit 1
python3 tools/bench/raster_charts/generate_cases.py "$OUT/suite"

# 3. Run canonical 42-sheet suite (Reader A + Reader B + adjudicator + upgraded scorer)
python3 tools/bench/raster_charts/run_suite.py \
  --suite "$OUT/suite" \
  --bin target/release/examples/raster_chart_read \
  --out "$OUT/run_bands" \
  --ocr-mode bands

# 4. Run paired texture-vs-luma ablation on 6 unrelated published-data scanned charts
python3 tools/bench/raster_charts/run_public_scanned_ablation.py \
  --bin target/release/examples/raster_chart_read \
  --out "$OUT/public_ablation"

# 5. Inspect opening-case legend swap directly
target/release/examples/raster_chart_read "$OUT/suite/inputs/case_01.png" --dpi 200 --reader both --evidence "$OUT/case_01_ev.png"
target/release/examples/raster_chart_read "$OUT/suite/inputs/case_02.png" --dpi 200 --reader both --evidence "$OUT/case_02_ev.png"
```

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
| `tools/bench/raster_charts/score_charts.py` | `132e60105e6839e0ca1e7ead537c3c8217b254e191b2947777783ccb8d0aa970` |
| `tools/bench/raster_charts/trial_output.py` | `7ef52190ac80d2e4e8ceab4f300859b4de53a64ded8d2b7001883dbdccf451c3` |
| `tools/bench/raster_charts/run_suite.py` | `c1638b5a95985c6fd3c34cd201770df03bfd6a6a304e6e5518c1a30cb2af9527` |
| `tools/bench/raster_charts/run_additional_trials.py` | `b6daeefa43b351ab3ffcb3d28556a28d8a003198a626e7d77babb1d5dd5e74cd` |
| `tools/bench/raster_charts/run_expanded_and_blind_v2.py` | `877a5768f53a0263ee712f2d421866bff78febd71b88c9e8b501f5f035e35bc2` |
| `tools/bench/raster_charts/run_public_scanned_ablation.py` | `38e74ee94cbdea671fa4a207f68c8936e3ebf18dce241bb7bc735701f5459d38` |
| `libpdfium.so` (build 8066, external) | `7670b3c597b02dfa3f98b23b49c3bb52536312f1ea686b739321731b6011f5a9` |
| Generated `examiner_truth.json` (external) | `1f0d9ab39c8620498a98245d49bd6c99cbfe58da55f7779b2ac963157037e5c8` |
| Generated `inputs/case_01.pdf` (image-only, 0 native text) | `d8512c4ffe08620dc2ee40f8e02ff5bbf3ae11ce893dcb6cdb9f1bd094cd5646` |
| Generated `inputs/case_02.pdf` (image-only, legend swapped) | `83863dab770d3cd0e08f50284a87c05572d88cc2f4f6148c439831ef0a4d933e` |
| Generated `inputs/case_03.pdf` (image-only, zero + missing) | `9e966493279594ede3aebb720baeabbcd8ee5ff5b794f000838ea464ae7fa29d` |

Verification of image-only PDFs: `pdftotext inputs/case_01.pdf -` outputs 1 byte (`\x0c`, zero native text), and `pdfimages -list inputs/case_01.pdf` reports a single embedded RGB bitmap.

---

## 4. Comparative Outcomes, Ablations, Adverse Cases, and Cost

### 4.1 Direct `librarian parse` vs Studio `librarian rip` vs Galileo (`84e4e6d`) vs Raster Readers

| Control Input | Base `librarian parse` (`71b0b25`) | Base Studio `librarian rip` (`71b0b25`) | Galileo `librarian-charts` (`84e4e6d`) | Raster Reader A (`direct_pixel`) | Raster Reader B (`contour_scene`) |
| :--- | :--- | :--- | :--- | :--- | :--- |
| `case_01.pdf` (image-only) | `<!-- picture: ... -->` (0 values) | Empty `picture` block (0 values) | 0 scenes / 0 charts (vector-only) | **8/8 exact**, series resolved (`Q1..Q4`) | **8/8 exact**, series resolved (`Q1..Q4`) |
| `case_01_vector.pdf` vs `case_02_vector.pdf` | Byte-for-byte identical flat text; 0 data values; blind to legend swap | Byte-for-byte identical blocks; rotated Y-title tagged `footer running`; blind to legend swap | 8/8 exact (`0.12–0.26 ms`); swaps `Foundry`/`Machining` because PDFium maps single hatch to `[191,191,191]` vs `[0,0,0]` | **8/8 exact**; swaps `Foundry` ↔ `Machining` on raster ink/pattern | **8/8 exact**; swaps `Foundry` ↔ `Machining` on raster ink/pattern |
| `stress_dual_hatch_opposing_vector.pdf` (`////` vs `\\\\`) | 0 values | 0 values | **Collapses BOTH series into 1 `[191,191,191]` series** named `"South"` with 8 empty-category rows (`confidence: 0.95`); concatenates `"North"` into title | **8/8 exact** (`North` vs `South`, orientation separation `0.75`) | **8/8 exact** (`North` vs `South`, orientation separation `0.75`) |
| `case_03_vector.pdf` / `case_03.png` (zero vs missing) | 0 data values | 0 data values | Returns `null` for BOTH `Foundry Q2 = 0` and `Machining Q3 = missing` (zero-recovery safeguard requires >= 3 labeled bars) | Distinguishes `Foundry Q2 = zero (0.0)` vs `Machining Q3 = missing` | Distinguishes `Foundry Q2 = zero (0.0)` vs `Machining Q3 = missing` |
| `var_close_labels_studio_vector.pdf` | Fuses `"0 North South East West Plant Plant Plant Plant"` and `"150 142"` | Same fusion; tags top tick `"200"` as `page_number running` | 4/4 exact (`0.096 ms`) | **4/4 exact** from pixels (raw measured geometry 4/4 exact) | **4/4 exact** from pixels (raw measured geometry 4/4 exact) |
| Panel-fill column control (`#f4f6f9` panel) | Same label and tick fusion | Same fusion; `"200"` tagged `page_number` (`column_charts` did not fire) | Not run | **4/4 exact** from pixels | **4/4 exact** from pixels |

Architectural note on Galileo's `librarian-charts`: Galileo models fill solely as flat RGB `Ink = [u8; 3]`, which suffices for solid black vs one hatch pattern (PDFium fallback `[191,191,191]`), but provably collapses two opposing monochrome hatch patterns (`////` vs `\\\\`) into one series with `confidence: 0.95`. Both raster readers recover `////` vs `\\\\` cleanly from pixel gradient orientation.

### 4.2 Opening Cases (Run 11): Band-Isolated OCR vs Native-Words Paired Control (with Separate Raw Measured Geometry)

| Metric (Opening Cases: 5 charts, 39 points) | Direct + Band OCR | Contour + Band OCR | Direct + Native Words | Contour + Native Words |
| :--- | :---: | :---: | :---: | :---: |
| Charts detected | 5 / 5 | 5 / 5 | 5 / 5 | 5 / 5 |
| Charts wholly correct | **4 / 5**\* | **4 / 5**\* | **4 / 5**\* | **4 / 5**\* |
| Full-population accuracy (reported `number`) | **97.44% (38 / 39)** | **97.44% (38 / 39)** | **97.44% (38 / 39)** | **97.44% (38 / 39)** |
| Raw geometry accuracy (`measured_number`, ignoring printed labels) | **100.0% (39 / 39)** | **100.0% (39 / 39)** | **100.0% (39 / 39)** | **100.0% (39 / 39)** |
| Accepted points with printed labels (`printed != null`) | 16 / 39 | 16 / 39 | 16 / 39 | 16 / 39 |
| Confident wrong series / unmatched / extra | **0 / 0 / 0** | **0 / 0 / 0** | **0 / 0 / 0** | **0 / 0 / 0** |
| Reported median / P95 error (units) | 0.282 / 0.534 | 0.123 / 0.375 | 0.305 / 0.545 | 0.147 / 0.387 |
| **Raw measured median / P95 error (units)** | **0.394 / 0.534** | **0.235 / 0.375** | **0.385 / 0.545** | **0.227 / 0.387** |
| Raw measured median / P95 error (% span) | 0.179% / 0.243% | 0.107% / 0.170% | 0.175% / 0.248% | 0.103% / 0.176% |
| 95% interval coverage | 84.62% | **97.44%** | 84.62% | **97.44%** |

\* The sole non-matching reported point is `case_05` Foundry Q3, where the printed label `"195"` intentionally contradicts the drawn bar height `168.0`. Both readers flag `state: "conflict"`, preserve `printed: 195` alongside `measured_number: 168.39 ± 0.45`, and therefore score **39/39 (100.0%) on raw measured geometry**.

**Sequential category OCR normalization**: When `n >= 3` categories and `n - 1` of them form an exact `<prefix><int>` progression `k_0 + i`, `normalize_sequential_categories` repairs a single classic OCR digit confusable (`Ql -> Q1`, `202O -> 2020`) and records the raw OCR token in `warnings`, while leaving non-sequential labels (`Al, Bob, Cal, Dan`) untouched (verified by unit test). This eliminated all 10 `Q1 -> Ql` Tesseract 5.3.4 omissions without hardcoding any domain string.

### 4.3 OCR Architecture Ablation: Whole-Image OCR vs Geometry-First Band-Isolated OCR

| Suite Bucket | Whole-Image OCR (Direct) | Band-Isolated OCR (Direct, Run 11) | Whole-Image OCR (Contour) | Band-Isolated OCR (Contour, Run 11) |
| :--- | :---: | :---: | :---: | :---: |
| Opening cases detected | 0 / 5 (0.0% full-pop) | **5 / 5 (97.44% full-pop, 100% raw geom)** | 0 / 5 (0.0% full-pop) | **5 / 5 (97.44% full-pop, 100% raw geom)** |
| Controlled variants detected | 5 / 11 (10.8% full-pop) | **11 / 11 (87.69% full-pop, 57/57 = 100% acc)** | 5 / 11 (10.8% full-pop) | **11 / 11 (87.69% full-pop, 57/57 = 100% acc)** |
| Impostors rejected | 4 / 4 | **4 / 4** | 4 / 4 | **4 / 4** |
| Photocopy sweep detected | 10 / 22 (0 accepted) | **22 / 22 (96/96 = 100% acc, 0 ws)** | 2 / 22 (0 accepted) | **22 / 22 (96/96 = 100% acc, 0 ws)** |

### 4.4 Controlled Single-Factor Variants (11 Charts) and Impostors (4 Canonical + 4 Harder Stress)

| Suite / Case | Direct Pixel (Run 11) | Contour Scene (Run 11) |
| :--- | :--- | :--- |
| Canonical 11 variants (`var_pil_independent`, `var_nonzero_baseline`, `var_negative_bars`, `var_log_scale`, `var_inverted_axis`, `var_stacked_bars`, `var_horizontal_bars`, `var_color_grouped`, `var_color_grouped_bw_copy`, `var_dual_axis`, `var_close_labels_studio`) | **11/11 det, 10/11 wholly correct + 1 B&W abstained**, `57/57 = 100.0%` accepted & raw measured (`printed=4/57`, `m_med=0.298 u`, `ws=0`, `unm=8` [abstained], `ext=0`) | **11/11 det, 10/11 wholly correct + 1 B&W abstained**, `57/57 = 100.0%` accepted & raw measured (`printed=4/57`, `m_med=0.210 u`, `ws=0`, `unm=8` [abstained], `ext=0`) |
| Stress 8 capabilities (`stress_dual_hatch_opposing`, `stress_external_right_legend`, `stress_external_top_legend`, `stress_frameless_economist_bar`, `stress_line_single`, `stress_line_multi_color`, `stress_line_multi_bw_copy`, `stress_line_solid_vs_dashed`) | **8/8 det, 7/8 wholly correct + 1 B&W line abstained**, `55/55 = 100.0%` accepted & raw measured (`printed=0/55`, `ws=0`, `unm=10` [abstained], `ext=0`) | **8/8 det, 7/8 wholly correct + 1 B&W line abstained**, `55/55 = 100.0%` accepted & raw measured (`printed=0/55`, `m_med=0.095 u`, `ws=0`, `unm=10` [abstained], `ext=0`) |
| Canonical 4 impostors (`plain_table`, `decorative_rect`, `signature_ledger`, `org_diagram`) | **4 / 4 rejected (0 invented charts)** | **4 / 4 rejected (0 invented charts)** |
| Harder 4 impostors (`financial_statement`, `prose_with_rules`, `flowchart`, `equation_box`) | **4 / 4 rejected (0 invented charts)** | **4 / 4 rejected (0 invented charts)** |

### 4.5 Paired Texture-vs-Luminance Ablation on Unrelated Published-Data Scanned Charts (PR #135 Inquiry)

Six unrelated official statistical datasets (U.S. BLS unemployment, U.S. EIA generation mix, Federal Reserve/FRED Treasury yields, World Bank regional GDP growth, U.S. Census housing starts via ReportLab, and OECD CPI components) were rendered in monochrome/print styles with realistic flatbed scan degradation (`0.45°–0.65°` skew, Gaussian blur, illumination gradient, and paper grain) and evaluated with full `InkSignature` + dash occupancy (`default`) versus CIE Lab color + mean luminance/ink density alone (`--no-texture`):

| Unrelated Scanned Dataset (52 target points) | Default (`use_texture=true`) Direct / Contour | Ablation (`--no-texture`) Direct / Contour | Mechanism |
| :--- | :--- | :--- | :--- |
| `pub_bls_unemployment_opposing_hatch` (`2020` `////` vs `2023` `\\\\`, 0.65° scan) | **8/8 exact (`meas=8/8, ws=0`)** / **8/8 exact** | **Abstained (`0/0, abs=True, ws=0`)** / **Abstained** | Opposing diagonal hatching has identical average luminance; Sobel orientation separates cleanly only when texture is enabled. |
| `pub_eia_generation_solid_vs_hatch` (`Gas` solid vs `Renewables` `///`, -0.55° scan) | **10/10 exact (`meas=10/10, ws=0`)** / **10/10 exact** | **10/10 exact** / **10/10 exact** | Mean ink density (`1.00` vs `0.26`) suffices without texture. |
| `pub_fred_yields_solid_vs_dashed` (`Two-Year` solid vs `Ten-Year` dashed, 0.45° scan) | **10/10 exact (`meas=10/10, ws=0`)** / **10/10 exact** | **Abstained (`0/0, abs=True, ws=0`)** / **Abstained** | Equal-black curves separate only via slope-tracking dash occupancy. |
| `pub_census_housing_reportlab_scan` (`Single` `#1f1f1f` vs `Multi` `#bdbdbd`, ReportLab) | **8/8 exact (`meas=8/8, ws=0`)** / **8/8 exact** | **8/8 exact** / **8/8 exact** | Luminance contrast suffices without texture. |
| `pub_oecd_cpi_isoluminant_bw_copy` (`Food` vs `Energy`, isoluminant B&W copy) | **Honest abstention (`abs=True, ws=0`)** / **Abstained** | **Honest abstention (`abs=True, ws=0`)** / **Abstained** | Both modes refuse to guess when copy collapses ink contrast. |
| `pub_worldbank_gdp_hv_hatch` (`East Asia` `---` vs `South Asia` `|||`, -0.50° scan) | Abstained (`unresolved`, `ws=0`) / Abstained | Abstained (`ws=0`) / Abstained | Adverse case kept un-tuned: framed `---` swatch's top/bottom borders merged into horizontal hatch rows, leaving 1 of 2 swatches unmatched (`0` wrong series). |
| **Aggregate (6 unrelated scanned charts)** | **4/6 wholly correct, 36/52 (69.23%) full-pop, 36/36 (100%) accepted & raw geom, 0 ws, 0 extra** | **2/6 wholly correct, 18/52 (34.62%) full-pop, 18/18 (100%) accepted & raw geom, 0 ws, 0 extra** | **Texture + orientation + dash occupancy doubled full-population recovery (`+34.6 pp`) with zero confident wrong series.** |

### 4.6 Blind Trials (Strictly Separated: Historical Blind v1, Post-Fix Blind v1 Regression, and Sealed Blind v2)

#### A. Blind v1 (5 Unseen Charts: Historical First Run vs Post-Fix Regression)

| Run | Direct Pixel | Contour Scene | Notes |
| :--- | :--- | :--- | :--- |
| **Historical Blind v1 (Milestone 1, sealed first run)** | 4/5 det, 3/5 wholly correct, `21/21 (100%)` acc, `61.76%` full-pop, `0 ws` | 4/5 det, 3/5 wholly correct, `21/21 (100%)` acc, `61.76%` full-pop, `0 ws` | Missed `blind_01_reportlab` (right-side legend swatches) and `blind_02_serif_150dpi` (`-$60` currency sign order). |
| **Blind v1 Regression (Run 11, after general fixes)** | **5/5 det, 5/5 wholly correct, `34/34 (100.0%)` full-pop & raw measured (`printed=5/34`, `m_med=0.278 u`, `cov=97.1%`, `0 ws`, `0 extra`)** | **5/5 det, 5/5 wholly correct, `34/34 (100.0%)` full-pop & raw measured (`printed=5/34`, `m_med=0.177 u`, `cov=94.1%`, `0 ws`, `0 extra`)** | Both fixes (currency-sign parsing + right-side swatch probing) verified; no longer counted as blind. |

#### B. Fresh Sealed Blind v2 (7 Completely Unseen Charts — Single Run, Zero Post-Hoc Tuning)

Executed **once** on frozen Rust code (`gutenberg_run10_blind_v2_sealed`). Zero code changes were made in response to any `Blind v2` result:

| Blind v2 Case | Engine / Style / DPI | Direct Pixel & Contour Scene | Outcome & Honest Root-Cause Diagnosis |
| :--- | :--- | :--- | :--- |
| `blind2_03_pil_stacked_hatch` | PIL stacked bars (solid + `\\\` hatch) | **8 / 8 exact (`meas=8/8, ws=0`)** | Wholly correct on first sight. |
| `blind2_04_frameless_line` | Frameless Economist-style 3-series color line | **12 / 12 exact (`meas=12/12, ws=0`)** | Wholly correct on first sight. |
| `blind2_05_300dpi_percent_neg` | 300 DPI negative percentage bar chart (`-20%..40%`) | **4 / 4 exact (`meas=4/4, ws=0`)** | Wholly correct on first sight. |
| `blind2_07_skewed_scan_ext_legend` | Skewed scanned bar chart + external right legend | **8 / 8 exact (`meas=8/8, ws=0`)** | Wholly correct on first sight. |
| `blind2_01_reportlab_horiz` | ReportLab horizontal bar chart (`Depot A..D`) | Detected, `0/0 (4)`, `unm=4, ext=4, ws=0` | **All 4 bar measurements exact within `0.41 units`** (`174.25, 96.41, 218.35, 145.23` vs `174, 96, 218, 145`), but ReportLab Helvetica inter-word spacing caused `extract_categories` to emit `['Depot','D','Depot','C',...]` instead of `'Depot D'`. |
| `blind2_06_150dpi_log_bar` | 150 DPI log10 bar chart (`Node 1..4`, `1..10000`) | Detected, `0/0 (4)`, `unm=4, ext=4, ws=0` | **All 4 log values exact within `1.8%`** (`24.19, 385.1, 4276.6, 116.5` vs `24, 380, 4200, 115`), but 150 DPI word gap split `'Node 1'` into `['Node','1']`. |
| `blind2_02_reportlab_line` | ReportLab 2-series line chart (`Line A`, `Line B`) | Detected, `0/0 (10)`, `ws=10, unm=10, ext=10` | **Adverse failure (10 confident wrong-series points)**: `Line B` recovered 5/5 exact (`69.94, 56.04, 61.98, 44.16, 77.68` vs `70, 56, 62, 44, 78`), but thin 1-pt blue `Line A` missed and right-side swatch fused onto legend OCR (`'Lin A'`, `'Line BR'`), miscrediting the baseline. |

**Aggregate Sealed Blind v2 (Direct / Contour)**: **7/7 detected, 4/7 wholly correct, `32/32 (100.0%)` accepted-only & raw measured accuracy (`m_med = 0.160 / 0.137 u`, `0.158% / 0.162%` span), `64.0%` full-population accuracy, `10` confident wrong series (all on `blind2_02_reportlab_line`), `18` unmatched targets, `18` extra predictions.** The 3 honest misses point directly to two concrete future improvements: (1) wider horizontal word-phrase grouping tolerance in `extract_categories` (`Depot A`, `Node 1`), and (2) thinner-stroke sensitivity + right-side swatch separation for ReportLab line charts.

### 4.7 Dual-Reader Reconciliation & Answer-Key-Free Self-Adjudication

`reconcile()` computes `IntrinsicQuality` for each reader purely from intrinsic geometric signals (axis RMS residual + `R^2`, bar-width coefficient of variation `mark_width_cv`, slot coverage, and ink assignment margin) with a strict conservative abstention veto (never overriding `"ambiguous"` with a guess).

- **Live bug caught automatically during Run 10**: When `split_touching_bar_span_vertical` initially omitted `mask_boxes` in Reader A, the answer-key-free adjudicator immediately flagged `var_close_labels_studio` (`mark_geometry_score: 0.18` on Direct vs `1.00` on Contour) and selected `contour_scene` without seeing any answer key. Fixing `mask_boxes` restored full Reader A/B parity in Run 11.
- **Run 11 canonical 42-sheet adjudication counts**: `27 agreed`, `7 abstain` (conservative abstention preserved on `var_color_grouped_bw_copy` and `L06..L08`), `4 rejected` (all 4 impostors), `4 adjudicated` (`L09..L10` extreme toner-blackout copies where both readers emitted `unresolved` and Direct retained cleaner bar-width uniformity).

### 4.8 Cost, Latency, Peak RSS, and Remaining Untested Territory

Measured on Linux x86_64 via `os.wait4` (`ru_maxrss`) and wall-clock timers (Run 11):

| Workload | Milestone 1 Wall (ms) | Run 11 Wall (ms) | Peak RSS (MB) | Outcome |
| :--- | :---: | :---: | :---: | :--- |
| Single chart crop (`case_01.png`, 1440x960, both readers + band OCR) | 972.8 | 1122.7 | 123.63 | `direct=ok, contour=ok` |
| Whole-page chart sheet (`case_01_fullpage.png`, 1700x2200, 200 DPI) | 1504.9 | 1157.0 | 123.63 | `located_crops=1, charts=1` |
| **Whole-page plain prose (`plain_prose_page.png`, 1700x2200, 200 DPI)** | 1474.4 | **71.88 (`20.5x` faster)** | 123.63 | `located_crops=0, charts=0` (0 false positives, 0 OCR calls) |
| Impostor plain table (`1200x760`) | 213.1 | 238.8 | 123.63 | `direct=rejected, contour=rejected` |
| Impostor signature ledger (`1200x760`) | 176.8 | 190.6 | 123.63 | `direct=rejected, contour=rejected` |

Peak RSS is `123.6 MB` (`~1.5%` of an 8 GB M2 Mac mini). Plain non-chart pages now pay `71.9 ms` pixel-only pre-filtering with zero OCR or deskew invocations.

**Remaining untested territory**:
- Scatter plots, pie/donut charts, box-and-whisker plots, area charts, and 3D perspective charts.
- Multi-page archival scans with coffee stains, heavy book-gutter curvature, or `> 5°` skew.
- Non-Latin scripts (CJK/RTL axis labels) and macOS Apple Vision OCR integration.
- Direct Apple Silicon M2 execution (Linux x86_64 measurements only; see Section 5).

### 4.9 Literature & External License Review

| Project | License | Relevance & Reuse Boundary |
| :--- | :--- | :--- |
| WebPlotDigitizer | AGPL-3.0 | Operator-assisted axis calibration and color-mask curve tracing. Copyleft AGPL-3.0; reference concepts only, zero code copied. |
| ChartQA | GPL-3.0 | Benchmarks chart QA rather than full series table recovery; defines bounding-box provenance conventions. GPL-3.0; not bundled or copied. |
| Vega-Lite / `vl-convert` | BSD-3-Clause | Declarative chart grammar useful as a future independent fixture generator. Permissive; not added as a dependency. |
| ParseBench | Apache-2.0 | v1/v2 severity-aware chart scoring and documented scientific-notation (`1e3`) parser pitfall (issue #345 — verified in `scale.rs` unit tests). |

---

## 5. Conflicts, Dependencies, and Shortest Remaining Mac M2 Check

- **Conflicting files**: None. `crates/librarian-raster-charts/` is a standalone leaf crate; `Cargo.toml` adds one line (`"crates/librarian-raster-charts"`) to `workspace.members`. Existing crates (`librarian-core`, `librarian-native`, `librarian-cli`) are untouched.
- **New external crate dependencies**: **Zero**. `crates/librarian-raster-charts/Cargo.toml` uses only existing workspace crates (`image`, `serde`, `serde_json`, `schemars`, `anyhow`).
- **CI checks verified on Linux**:
  - `cargo fmt --check`: pass (0 diffs).
  - `cargo clippy -p librarian-raster-charts --all-targets -- -D warnings`: pass (0 warnings).
  - `cargo test -p librarian-raster-charts`: 6 passed, 0 failed.
  - `cargo test -p librarian-core --lib`: 55 passed, 0 failed.

### Shortest Remaining Mac M2 (8 GB) Check for Root

```bash
git checkout gutenberg/raster-charts
cargo test -p librarian-raster-charts
cargo build --release -p librarian-raster-charts --example raster_chart_read
OUT=$(mktemp -d) || exit 1
python3 tools/bench/raster_charts/generate_cases.py "$OUT/suite"
/usr/bin/time -l target/release/examples/raster_chart_read "$OUT/suite/inputs/case_01.png" --dpi 200 --reader both > "$OUT/c1.json"
/usr/bin/time -l target/release/examples/raster_chart_read "$OUT/suite/inputs/case_02.png" --dpi 200 --reader both > "$OUT/c2.json"
/usr/bin/time -l target/release/examples/raster_chart_read "$OUT/suite/photocopy_sweep/case_01_copy_L06.png" --dpi 200 --reader both > "$OUT/l06.json"
```

Confirm on M2: (1) `c1.json` and `c2.json` swap `Foundry` ↔ `Machining` identically with `adjudication_status: "agreed"`, (2) `l06.json` reports `series_assignment_status: "ambiguous"` and `adjudication_status: "abstain"`, and (3) `maximum resident set size` from `/usr/bin/time -l` remains `< 200 MB` and wall time `< 1.5 s`.

---

## 6. Disposition Recommendation

| Component | Disposition | Rationale |
| :--- | :---: | :--- |
| `crates/librarian-raster-charts` (dual readers + band-isolated OCR + ink/orientation separability abstention + answer-key-free adjudicator + evidence PNGs) | **Adopt** (as standalone crate) | Zero new deps, zero conflicts, `97.44%` full-pop / `100%` raw measured geometry on opening cases, `100%` accepted & raw geometry on canonical variants, stress suite, Blind v1 regression, and public scanned texture ablation (`+34.6 pp` over `--no-texture`), `8/8` impostors rejected, `71.9 ms` plain-prose whole-page cost, `123.6 MB` peak RSS. |
| Wiring automatic raster chart extraction into default `librarian parse` | **Hold** (narrower remaining checklist) | Milestone 1 hold items (plain-prose 1.4 s overhead, `Q1->Ql` sequential OCR, ReportLab right swatches, 150 DPI currency signs, Contour photocopy hardening) are now resolved. Before wiring into default `librarian parse`, complete: (a) the M2 check above, (b) the 2 open findings surfaced by sealed `Blind v2` (multi-word category phrase grouping on ReportLab/150 DPI and thin 1-pt ReportLab line-legend separation), and (c) native/Apple Vision OCR adapter wiring. |
| Whole-image OCR (`--ocr-mode whole`) on hatched raster charts | **Retire** | Fails 0/5 on opening cases and 5/11 (10.8% full-pop) on variants; superseded decisively by geometry-first band-isolated OCR. |

---

## 7. The Bad Photocopy Sweep (Placed Last in Packet)

### Experimental Setup

Both opening impressions — `case_01` (`Foundry` = solid black, `Machining` = fine diagonal hatching `//////////`) and `case_02` (legend ink samples swapped, bars and text identical) — were passed through a uniform global photocopy optical model across 11 progressive severity steps `L00..L10` (`22` sheets total). Every pixel on the page undergoes the identical physics with **zero region masks**:

1. Optical blur PSF: Gaussian filter `sigma = 0.20 + 0.13 * L` (`0.20 .. 1.50 px`).
2. Dark xerographic toner exposure S-curve: `1 / (1 + exp(-steepness * (blurred - exposure)))` with `exposure = 0.45 + 0.038 * L` (`0.450 .. 0.830`) and `steepness = 10.0 + 1.2 * L`.
3. Paper grain (`noise_std = 0.010 + 0.002 * L`), dark toner speckle, and progressive feeder skew (`0.20° .. 0.60°`).

Pure-Rust deskew (`crates/librarian-raster-charts/src/deskew.rs`) estimates and corrects the feeder skew before calibration to within `±0.02°`.

### Exact Transition Curve (`L00..L10`, Normal & Legend-Swapped, Run 11)

Threshold: `SWATCH_SEP_FLOOR = 0.22` (`crates/librarian-raster-charts/src/ink.rs`). After hardening Contour Reader B's baseline flood-fill closure and whisker-stripping column projection, **both readers agree identically across every photocopy level with zero confident wrong series**.

| Level | Blur `σ` (px) | Toner Exposure | Skew (°) | `case_01` Min Swatch Dist | `case_02` Min Swatch Dist | Bar Cluster Dist | Direct Status (`case_01` / `case_02`) | Contour Status (`case_01` / `case_02`) | Confident Wrong Series (Direct / Contour) |
| :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: |
| `L00` | 0.20 | 0.450 | 0.20 | 0.9513 | 0.9312 | 0.9378 | `resolved` / `resolved` | `resolved` / `resolved` | 0 / 0 |
| `L01` | 0.33 | 0.488 | 0.24 | 0.9503 | 0.9302 | 0.9297 | `resolved` / `resolved` | `resolved` / `resolved` | 0 / 0 |
| `L02` | 0.46 | 0.526 | 0.28 | 0.9210 | 0.9164 | 0.9279 | `resolved` / `resolved` | `resolved` / `resolved` | 0 / 0 |
| `L03` | 0.59 | 0.564 | 0.32 | 0.9067 | 0.9183 | 0.9242 | `resolved` / `resolved` | `resolved` / `resolved` | 0 / 0 |
| `L04` | 0.72 | 0.602 | 0.36 | 0.8808 | 0.9251 | 0.8868 | `resolved` / `resolved` | `resolved` / `resolved` | 0 / 0 |
| `L05` | 0.85 | 0.640 | 0.40 | **0.7621** | **0.7366** | **0.7511** | **`resolved` / `resolved`** | **`resolved` / `resolved`** | **0 / 0** |
| **`L06`** | **0.98** | **0.678** | **0.44** | **0.1562** | **0.1534** | **0.1650** | **`ambiguous` / `ambiguous`** | **`ambiguous` / `ambiguous`** | **0 / 0** |
| `L07` | 1.11 | 0.716 | 0.48 | 0.0783 | 0.0792 | 0.0676 | `ambiguous` / `ambiguous` | `ambiguous` / `ambiguous` | 0 / 0 |
| `L08` | 1.24 | 0.754 | 0.52 | 0.0281 | 0.0205 | 0.0149 | `ambiguous` / `ambiguous` | `ambiguous` / `ambiguous` | 0 / 0 |
| `L09` | 1.37 | 0.792 | 0.56 | — | — | — | `unresolved` / `unresolved` | `unresolved` / `unresolved` | 0 / 0 |
| `L10` | 1.50 | 0.830 | 0.60 | — | — | — | `unresolved` / `unresolved` | `unresolved` / `unresolved` | 0 / 0 |

Both Direct Reader A and Contour Reader B achieved **12/12 wholly correct charts (`96/96 = 100.0%` accepted-only AND `100.0%` raw measured geometry; Direct `median_err = 0.407 u`, `p95_err = 0.597 u`; Contour `median_err = 0.393 u`, `p95_err = 0.683 u`)** across `L00..L05`, switched simultaneously to `ambiguous` at `L06`, and recorded **0 confident wrong series** across all 22 photocopy sheets.

### Where the Reader Puts Down Its Pencil

- **Last resolved copy (`L05`, `σ = 0.85 px, exposure = 0.640`)**: Diagonal hatching alleys remain visible inside both the legend swatch and bar interiors (`min_swatch_distance = 0.7621` on `case_01`, `0.7366` on `case_02`). The evidence crop (`case_01_copy_L05_evidence.png`) frames `Foundry` in red and `Machining` in green, and its 4x zoomed bottom strip shows solid black beside distinct diagonal hatching.
- **Exact abstention onset (`L06`, `σ = 0.98 px, exposure = 0.678`)**: Both Reader A and Reader B simultaneously drop below the `0.22` physical separability floor (`min_swatch_distance = 0.1562` on `case_01`, `0.1534` on `case_02`; `bar_cluster_distance = 0.1650`) and emit:
  > `Legend swatches 'Foundry' (solid_black, ink=1.00, tex=0.00) and 'Machining' (solid_black, ink=1.00, tex=0.00) are indistinguishable (distance 0.156 < 0.22)`
  The reader retains every calibrated bar height (`[142.3, 96.4, 168.4, 124.4]` and `[88.3, 174.3, 118.5, 192.5]`) as unnamed slots (`name: null`, `name_status: "ambiguous"`) rather than guessing department ownership, sets `adjudication_status: "abstain"`, and frames all swatches and bars in amber on `case_01_copy_L06_evidence.png`.
- **Complete fill-in (`L08`, `σ = 1.24 px, exposure = 0.754`)**: Hatching alleys are completely filled solid black (`min_swatch_distance = 0.0281`, `bar_cluster_distance = 0.0149`), while `"Foundry"`, `"Machining"`, `"0..200"`, and `"Q1..Q4"` remain legible. The 4x zoomed evidence strip (`case_01_copy_L08_evidence.png`) places all four amber-framed crops side by side — two identical solid-black legend swatches beside two identical solid-black bar interiors — showing at a glance why the sheet no longer carries the information needed to credit production to either department.
