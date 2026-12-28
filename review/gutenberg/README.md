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
2. `300a59f` — Deterministic benchmark generator, frozen scorer (`score_charts.py`), and trial runners under `tools/bench/raster_charts/`.
3. `e0b3a01` — Milestone 1 handoff report (`review/gutenberg/README.md`).
4. `4e3f8db` — Milestone 2 crate upgrades: pixel-only whole-page pre-filtering (`20.5x` plain-prose speedup), currency-signed ticks (`-$60`, `($20)`), right-side/external/framed/year legend discovery, sequential-axis OCR normalization, hardened Contour Reader B (`0` wrong series across all 22 photocopy sheets), opposing monochrome hatching (`////` vs `\\\\`), frameless gridline plots, touching grouped-bar splitting, scan-grain OCR whitening + axis-tick PSM-6 fallback, raster line charts (`line_reader.rs`), `--no-texture` ablation switch, and answer-key-free dual-reader self-adjudication + stage-independence audit in `reconcile.rs`.
5. `ff44a80` — Milestone 2 benchmark & scoring upgrades: adopts PR #135 `trial_output.py` output isolation across all runners, upgrades `score_charts.py` to report raw measured geometry (`measured_number`) separately from printed-label readings (`number`) and report `unmatched_targets` and `extra_predictions` independently, adds the expanded capability stress suite + sealed `Blind v2` harness (`run_expanded_and_blind_v2.py`), and adds the synthetic scanned-style texture ablation (`run_public_scanned_ablation.py`).
6. `76ed732` — Milestone 2 handoff report (`review/gutenberg/README.md`).
7. Milestone 3 hardening, versioned v2 examiner, and authentic published-table ablation (head of branch):
   - **Evidence-based dual-axis ownership & explicit abstention**: adds rotated left/right axis-title OCR bands (`bands.rs`) and `resolve_dual_axis_ownership` (`direct_reader.rs`) using axis title/tick unit overlap, chromatic spine/tick/title affinity, and printed bar-label fit instead of series-index order; sets `axis_assignment_status: "ambiguous"` and leaves values `null` when evidence is undecidable.
   - **11–13 px swatch erasure gap, framed line swatches, and baseline exclusion**: closes the `11..=13 px` swatch erasure gap in `bands.rs` while protecting `150–300 DPI` minus signs (`bh <= 5 && bw < 28`) and colored text glyphs; insets framed line swatches by 2 px with chromatic core sampling and excludes the X-axis spine `baseline_px` in `line_reader.rs`; protects outer horizontal legend frame borders in `probe_legend_swatch` without clipping `35 px` swatches or ReportLab/`---` swatches; fixes touching-bar seam localization (`split_touching_bar_span_vertical` / `split_contour_span_vertical`) for both framed and borderless bars.
   - **4-state zero-vs-cap separation & isolated zero OCR**: strictly separates `printed_and_measured`, `printed` (label-only zero with `measured_number: null` and `mark_bbox_px: null`), `measured` (cap-only zero), and `missing` in both vertical and horizontal bars, and adds baseline-prioritized PSM-10 recovery (`recover_isolated_interior_zeros`) without a forced digit whitelist.
   - **Line-chart robustness**: adds unique closest-point printed-word ownership and printed-vs-measured conflict detection (`ObservationState::Conflict`), enforces strict `--no-texture` exclusion of dash occupancy, and switches dash occupancy to per-side `left_occ.max(right_occ)` with order-independent bipartite matching so broken solid curves with `NaN` gaps remain invariant to legend order.
   - **Symmetric reconciliation & truthful evidence PNGs**: makes `reconcile_charts` bidirectionally symmetric across graduations, categories, series, and axes; separates reported (`max_value_delta_units`) from raw measured (`max_measured_delta_units`) disagreement so differing raw heights behind a shared printed label are caught; extends the abstention veto to `axis_assignment_status == "ambiguous"`; renders the adjudicated winning reader with an explicit reader/status banner and distinct per-crop filenames in `--whole-page` mode.
   - **Versioned v2 examiner (`score_charts_v2.py`) & unmodified published-table ablation (`run_published_texture_ablation.py`)**: leaves frozen `score_charts.py` (v1) untouched while adding `score_charts_v2.py` to fix six v1 scoring blind spots, reclassifying `run_public_scanned_ablation.py` as synthetic reconstructions with a restored Treasury tie control, and adding a 7-chart ablation built verbatim from unmodified official FRED, EIA, and BLS tables.

No generated PDFs, PNGs, raw benchmark datasets, model weights, or prediction files are committed. All test artifacts stay outside the repository in fresh isolated directories.

---

## 2. Claim, Test Memorandum, and Shortest Reproduction

### Claim

A standalone, zero-network Rust crate (`librarian-raster-charts`) recovers structured numerical tables, mark-by-mark pixel/page-point provenance, calibrated uncertainty bounds, four-state zero vs missing observation distinctions, printed-vs-measured conflicts, evidence-based dual-axis ownership, and visual evidence PNGs from raster bar and line chart images and image-only PDFs — including monochrome black-and-white charts distinguished solely by solid fill, diagonal/opposing hatching (`////` vs `\\\\`), or solid-vs-dashed strokes — while explicitly abstaining on series or axis ownership whenever photocopy degradation, B&W conversion, or missing axis cues make attribution undecidable.

### Test Memorandum

- **Incumbent**: Base Librarian (`71b0b25`) direct `librarian parse` and Studio `librarian rip` / `studio inspect`, plus peer vector reader `librarian-charts` (`84e4e6d`) on vector PDF controls.
- **Candidate**: `librarian-raster-charts` with two extraction paths and an answer-key-free reconciler:
  - **Reader A (`read_direct`)**: 1D pixel-projection axis finder (framed and frameless gridline plots), sub-pixel tick-stub refinement, baseline-anchored bar tracing with touching-bar and stacked-segment splitting, raster line recovery (`line_reader.rs`), evidence-based dual-axis ownership, and inset color/density/Sobel-orientation ink signatures (`InkSignature`).
  - **Reader B (`read_contour`)**: Separable morphological segment opening + border-closed flood-fill connected-component vectorization (`RasterScene`) with independent column-height bar segmentation and touching-bar splitting.
  - **Dual-Reader Reconciler (`reconcile`)**: Bidirectionally cross-checks graduations, categories, series, axes, reported values, and raw measured values across Reader A and Reader B, records an explicit stage-independence audit (`independence.independent_stages` vs `independence.shared_stages`), scores intrinsic geometric quality without an answer key (`score_intrinsic_quality`, enforcing a conservative abstention veto on both `series_assignment_status == "ambiguous"` and `axis_assignment_status == "ambiguous"`), and emits an annotated visual evidence PNG (`render_evidence_sheet`) of the adjudicated winning reader with an identity/status banner and 4x zoomed swatch-vs-bar inspection strips.
- **Explicit Stage-Independence Disclosure** (addressing PR #135 review):
  - *Independent between Reader A and Reader B*: axis spine detection, tick/gridline cross-check, bar segmentation (1D occupancy profiles vs morphological flood-fill connected components), touching-bar splitting, and bar height measurement.
  - *Shared between Reader A and Reader B*: OCR word extraction (`bands.rs`), legend swatch discovery (`discover_legend`), ink-to-legend matching (`match_series_to_legend_with_texture`), dual-axis ownership (`resolve_dual_axis_ownership`), bar table assembly (`assemble_bar_chart`), and line curve tracing (`recover_line_chart`). Dual agreement therefore independently verifies geometric axis and bar recovery, but does not independently verify OCR words, legend discovery, dual-axis text matching, or line tracing.
- **Examiners (`score_charts.py` v1 frozen; `score_charts_v2.py` v2 active)**:
  - `score_charts.py` (v1) is preserved byte-for-byte untouched for historical continuity.
  - `score_charts_v2.py` (v2) enforces:
    1. Linear axis tolerance `max(1.5% of axis_span, 0.5 units)`; pure `3.0%` relative tolerance on logarithmic axes (no `0.5`-unit floor on log scales).
    2. Explicit `axis` verification (`wrong_axis_points`, `charts_abstained_axis`).
    3. Strict sign verification (opposite-sign readings within `0.5` units around zero fail as `sign_errors`).
    4. Single-series name checking: allows unnamed single-series output (`null` / `Series 1` / `single_unnamed`), but rejects a confident wrong series name (`Sales` read as `Costs`).
    5. Separate `wholly_correct_reported` and `wholly_correct_measured` gates — `wholly_correct` requires both to pass non-vacuously — and never fabricates `measured_number = 0.0` for label-only zeros (`label_only_zeros` vs `measured_zeros`).
    6. Disaggregated failure taxonomy: `demonstrable_swaps` (predicted series names another known truth series), `unreadable_series_name_points` (with `unreadable_series_value_hits` / `unreadable_series_value_misses`), `absent_series_points`, `wrong_axis_points`, `sign_errors`, `value_errors`, and `unassigned_marks`.
- **Admission Criteria**:
  1. Correct series ownership swap when only legend ink samples are exchanged (`case_01` vs `case_02`) and correct axis ownership when dual-axis series or left/right axes are swapped, with explicit abstention when axis cues are absent.
  2. Exact four-state separation of genuine zero (`printed_and_measured`, `printed`, `measured`) vs `missing` observation (`case_03` and 4-state vertical/horizontal controls) and printed-vs-measured conflict retention (`case_05` and line controls).
  3. Zero confident wrong series names on degraded photocopies and isoluminant B&W copies.
  4. 100% rejection of non-chart impostors (8/8 across canonical and harder stress impostors).
  5. Peak memory well within 8 GB unified memory, low non-chart page overhead, and zero network calls.

### Shortest Reproduction

All benchmark runners (`run_suite.py`, `run_additional_trials.py`, `run_expanded_and_blind_v2.py`, `run_public_scanned_ablation.py`, `run_published_texture_ablation.py`) require a fresh `--out` directory via `trial_output.new_output` (`mkdir(mode=0o700)`), refusing existing directories so earlier trial outputs are never deleted or overwritten. Case identifiers embedded in output filenames are restricted by `trial_output.case_id` to 128 ASCII letters, digits, underscores, dots, and hyphens starting with a letter, digit, or underscore.

```bash
# 1. Verify crate tests, clippy, and build standalone CLI example
cargo test -p librarian-raster-charts
cargo clippy -p librarian-raster-charts --all-targets -- -D warnings
cargo build --release -p librarian-raster-charts --example raster_chart_read

# 2. Generate deterministic fixtures in a fresh external directory outside the repo
OUT=$(mktemp -d) || exit 1
python3 tools/bench/raster_charts/generate_cases.py "$OUT/suite"

# 3. Run canonical 42-sheet suite (Reader A + Reader B + adjudicator) and score under v2
python3 tools/bench/raster_charts/run_suite.py \
  --suite "$OUT/suite" \
  --bin target/release/examples/raster_chart_read \
  --out "$OUT/run_bands" \
  --ocr-mode bands
python3 tools/bench/raster_charts/score_charts_v2.py \
  --truth "$OUT/suite/examiner_truth.json" \
  --predictions "$OUT/run_bands/direct_predictions.json"

# 4. Run paired texture ON vs OFF ablation on 7 unmodified official government tables (scored under v2)
python3 tools/bench/raster_charts/run_published_texture_ablation.py \
  --bin target/release/examples/raster_chart_read \
  --out "$OUT/published_ablation"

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
| `tools/bench/raster_charts/score_charts.py` (v1, untouched) | `132e60105e6839e0ca1e7ead537c3c8217b254e191b2947777783ccb8d0aa970` |
| `tools/bench/raster_charts/score_charts_v2.py` (v2) | `5ad9d1eec035985c8ae183463956bcefcfbd12594c6e9b7a862c2072d8af461c` |
| `tools/bench/raster_charts/trial_output.py` | `7ef52190ac80d2e4e8ceab4f300859b4de53a64ded8d2b7001883dbdccf451c3` |
| `tools/bench/raster_charts/run_suite.py` | `c1638b5a95985c6fd3c34cd201770df03bfd6a6a304e6e5518c1a30cb2af9527` |
| `tools/bench/raster_charts/run_additional_trials.py` | `b6daeefa43b351ab3ffcb3d28556a28d8a003198a626e7d77babb1d5dd5e74cd` |
| `tools/bench/raster_charts/run_expanded_and_blind_v2.py` | `877a5768f53a0263ee712f2d421866bff78febd71b88c9e8b501f5f035e35bc2` |
| `tools/bench/raster_charts/run_public_scanned_ablation.py` | `b0dcb9febd6c3ab728c601ab2ac997a45bb23521371391199dc934971a4db1f6` |
| `tools/bench/raster_charts/run_published_texture_ablation.py` | `495430eb77cb2750f77100ede72c10909f9838aa0c41de075aea00f369626f92` |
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
| `case_03_vector.pdf` / `case_03.png` (zero vs missing) | 0 data values | 0 data values | Returns `null` for BOTH `Foundry Q2 = 0` and `Machining Q3 = missing` (zero-recovery safeguard requires >= 3 labeled bars) | Recovers `Foundry Q2 = zero (printed='0' + cap, source=printed_and_measured)` vs `Machining Q3 = missing` | Recovers `Foundry Q2 = zero (printed='0' + cap, source=printed_and_measured)` vs `Machining Q3 = missing` |
| `var_close_labels_studio_vector.pdf` | Fuses `"0 North South East West Plant Plant Plant Plant"` and `"150 142"` | Same fusion; tags top tick `"200"` as `page_number running` | 4/4 exact (`0.096 ms`) | **4/4 exact** from pixels (raw measured geometry 4/4 exact) | **4/4 exact** from pixels (raw measured geometry 4/4 exact) |
| Panel-fill column control (`#f4f6f9` panel) | Same label and tick fusion | Same fusion; `"200"` tagged `page_number` (`column_charts` did not fire) | Not run | **4/4 exact** from pixels | **4/4 exact** from pixels |

Architectural note on Galileo's `librarian-charts`: Galileo models fill solely as flat RGB `Ink = [u8; 3]`, which suffices for solid black vs one hatch pattern (PDFium fallback `[191,191,191]`), but provably collapses two opposing monochrome hatch patterns (`////` vs `\\\\`) into one series with `confidence: 0.95`. Both raster readers recover `////` vs `\\\\` cleanly from pixel gradient orientation.

### 4.2 Opening Cases (Run 12d): Band-Isolated OCR vs Native-Words Paired Control

| Metric (Opening Cases: 5 charts, 39 points) | Direct + Band OCR | Contour + Band OCR | Direct + Native Words | Contour + Native Words |
| :--- | :---: | :---: | :---: | :---: |
| Charts detected | 5 / 5 | 5 / 5 | 5 / 5 | 5 / 5 |
| Charts wholly correct (v1 & v2) | **4 / 5**\* (`rep=4, meas=5`) | **4 / 5**\* (`rep=4, meas=5`) | **4 / 5**\* (`rep=4, meas=5`) | **4 / 5**\* (`rep=4, meas=5`) |
| Full-population accuracy (reported `number`) | **97.44% (38 / 39)** | **97.44% (38 / 39)** | **97.44% (38 / 39)** | **97.44% (38 / 39)** |
| Raw geometry accuracy (`measured_number`, ignoring printed labels) | **100.0% (39 / 39)** | **100.0% (39 / 39)** | **100.0% (39 / 39)** | **100.0% (39 / 39)** |
| Accepted points with printed labels (`printed != null`) | **17 / 39**† | **17 / 39**† | **17 / 39**† | **17 / 39**† |
| Swaps / unreadable / wrong axis / sign / unmatched / extra | **0 / 0 / 0 / 0 / 0 / 0** | **0 / 0 / 0 / 0 / 0 / 0** | **0 / 0 / 0 / 0 / 0 / 0** | **0 / 0 / 0 / 0 / 0 / 0** |
| Reported median / P95 error (units) | 0.282 / 0.534 | 0.123 / 0.375 | 0.305 / 0.545 | 0.147 / 0.387 |
| **Raw measured median / P95 error (units)** | **0.394 / 0.534** | **0.235 / 0.375** | **0.385 / 0.545** | **0.227 / 0.387** |
| Raw measured median / P95 error (% span) | 0.179% / 0.243% | 0.107% / 0.170% | 0.175% / 0.248% | 0.103% / 0.176% |
| 95% interval coverage | 84.62% | **97.44%** | 84.62% | **97.44%** |

\* The sole non-matching reported point is `case_05` Foundry Q3, where the printed label `"195"` intentionally contradicts the drawn bar height `168.0`. Both readers flag `state: "conflict"`, preserve `printed: 195` alongside `measured_number: 168.39 ± 0.45`, and score **39/39 (100.0%) on raw measured geometry**.

† Direct inspection of Run 11's `case_03.png` output showed that Tesseract PSM 11 had dropped the isolated `"0"` above Foundry Q2, so `case_03` had been recovered from the baseline cap alone (`source: "measured"`, `printed: null`, `16/39` printed labels). With `recover_isolated_interior_zeros` (baseline-prioritized PSM 10 with no forced digit whitelist and normalized confidence `>= 0.55`), both readers now recover Foundry Q2 as `printed_and_measured` (`printed: "0"`, `measured_number: 0.0`, `mark_bbox_px: cap_box`, `17/39` printed labels) while keeping Machining Q3 `missing`.

### 4.3 Dual-Axis Ownership and Explicit Abstention Controls

Prior to Milestone 3, `direct_reader.rs` assigned series index `1` to `y2` positionally. Reversing bar and legend order in a dual-axis chart (`Sales ($M)` left `0..200`, `Margin (%)` right `0..40`) caused both series to be mapped onto `y2`, silently losing `$96M` on `Sales ($M)` in Q1 (`24.1` instead of `120.0`).

Replacing positional assignment with `resolve_dual_axis_ownership` (scoring axis-title and tick-unit overlap, chromatic spine/tick/title affinity, and printed bar-label fit with a global 1-to-1 assignment and an explicit `"ambiguous"` fallback) was tested across a four-way control matrix (both Direct and Contour agreed identically on all four):

| Control Chart | Ground Truth Axes & Values | Pre-Fix Result | Post-Fix Result (Direct & Contour) | Status |
| :--- | :--- | :--- | :--- | :---: |
| `dual_original.png` | `Sales ($M)` on `y` (`[120, 165, 140, 190]`), `Margin (%)` on `y2` (`[18, 26, 14, 32]`) | `Sales y`, `Margin y2` (positional luck) | `Sales y=[120.3, 165.3, 140.3, 190.3]`, `Margin y2=[18.1, 26.1, 14.1, 32.1]` | `agreed`, `resolved` |
| `dual_reversed.png` | Identical values; legend and bar left/right order swapped | **Both mapped to `y2`** (`Sales=[24.1, 33.1, 28.1, 38.1]`, `-$96M` in Q1) | `Sales y=[120.3, 165.3, 140.3, 190.3]`, `Margin y2=[18.1, 26.1, 14.1, 32.1]` | `agreed`, `resolved` |
| `dual_axes_swapped.png` | Left axis `0..40 (%)`, right axis `0..200 ($M)` | Misassigned by series index | `Sales y2=[119.9, 165.1, 139.9, 190.1]`, `Margin y=[18.0, 26.0, 14.0, 32.0]` | `agreed`, `resolved` |
| `dual_no_clues.png` | Neutral spines, unit/title cues stripped, no printed bar labels | Forced positional guess | `axis_assignment_status: "ambiguous"`, `axis: "ambiguous"`, all values `null`, `adjudication_status: "abstain"` | `abstain`, `ambiguous` |

### 4.4 Examiner v1 vs v2 Probes and Rescoring Untouched Historical Runs

`score_charts.py` (v1) remains untouched. Six synthetic probe fixtures verified each blind spot closed by `score_charts_v2.py`:

| Probe Scenario | `score_charts.py` (v1) | `score_charts_v2.py` (v2) |
| :--- | :--- | :--- |
| 1. Dual-axis `y` ↔ `y2` swap (exact numbers, wrong `axis`) | `wholly_correct = True` | `wholly_correct = False` (`wrong_axis_points = 2`) |
| 2. Sign flip (`-1.0` predicted vs `+1.0` truth on `-100..100`) | `wholly_correct = True` (within `3.0`-unit span tolerance) | `wholly_correct = False` (`sign_errors = 1`) |
| 3. Log-axis error (`1.4` vs `1.0` on `1..10000`, `40%` rel error) | `wholly_correct = True` (`0.5`-unit additive floor) | `wholly_correct = False` (`value_errors = 1`, pure `3%` relative) |
| 4. Single-series wrong name (`Sales` → `Costs` vs `Series 1`) | Both `wholly_correct = True` | `Costs`: `False` (`unreadable_series_name_points = 1`); `Series 1`: `True` |
| 5. Printed `"50"` masking measured `80.0`, and label-only zero | `wholly_correct = True`; label-only zero scored as `measured = 0.0` | `wholly_correct = False` (`rep=True, meas=False`); `label_only_zeros = 1`, `measured_points_evaluated = 0` |
| 6. Omitting Series A while reading B perfectly vs real A ↔ B swap | Both reported as `wrong_series_confident` | Omission: `swaps=0, absent=5, unreadable=0`; real swap: `swaps=10` |

Rescoring untouched historical outputs under `score_charts_v2.py` (strictly preserving historical sealed Run 10 and Run 11 outputs):

| Historical Untouched Artifact | `score_charts_v2.py` Result (Direct / Contour) | Key Finding Under v2 Decomposition |
| :--- | :--- | :--- |
| **Sealed Run 10 (`Blind v2`, 7 unseen charts, 50 pts)** | `4/7 wholly (rep=4, meas=4)`, `32/50` pts, **`demonstrable_swaps = 0`**, **`unreadable_series_name_points = 10` (`5 hits / 5 misses`)**, `absent = 0`, `wrong_axis = 0`, `sign = 0`, `unm = 18`, `ext = 18` | All 10 points previously reported under v1 `wrong_series_confident = 10` on `blind2_02_reportlab_line` were OCR-corrupted series names (`'Line BR'` matched `Line B` values `5/5`; `'Lin A'` read the X-axis spine `5/5`), **zero** were swaps between known series names. |
| **Run 11 Canonical Opening (5 charts, 39 pts)** | `4/5 wholly (rep=4, meas=5)`, `38/39` rep, `39/39` meas, `0` swaps/unreadable/wrong_axis/sign | Identical to Run 12d except `printed_label_points` rose `16 -> 17` in Run 12d (`case_03` `'0'`). |
| **Run 11 Canonical Variants (11 charts, 65 pts)** | `10/11 wholly` + 1 B&W abstained, `57/57` acc & meas, `0` swaps/wrong_axis/sign | Identical in Run 12d. |
| **Run 11 Photocopy Sweep (22 sheets, 176 pts)** | `12/22 wholly` (`L00..L05`, `96/96`), `10/22` abstained/unresolved, `0` swaps/wrong_axis/sign | Identical in Run 12d. |
| **Run 11 Stress (8 charts, 65 pts)** | `7/8 wholly` + 1 B&W abstained, `55/55` acc & meas, `0` swaps/wrong_axis/sign, `4/4` impostors | Compare Run 12d stress trade-off in Section 4.6 below. |

### 4.5 Controlled Variants, 4-State Zeros, Multi-DPI Text Safety, Line Controls, and Reconciler Controls

| Control / Suite (Run 12d) | Direct Pixel | Contour Scene | Notes |
| :--- | :--- | :--- | :--- |
| Canonical 11 variants (`var_pil_independent` .. `var_close_labels_studio`) | **11/11 det, 10/11 wholly + 1 B&W abstained**, `57/57 (100.0%)` acc & meas (`m_med=0.298 u`, `0` swaps/wrong_axis/sign/extra) | **11/11 det, 10/11 wholly + 1 B&W abstained**, `57/57 (100.0%)` acc & meas (`m_med=0.210 u`, `0` swaps/wrong_axis/sign/extra) | Identical under v1 and v2. |
| Canonical 4 impostors + Harder 4 stress impostors | **8 / 8 rejected (0 invented charts)** | **8 / 8 rejected (0 invented charts)** | Zero false positives. |
| 4-state zero-vs-cap (`zero_4state_vertical_reg.png` & `zero_4state_horizontal_reg.png`, 4 states × 2 orientations) | **8/8 exact** (`Both` → `printed_and_measured`, `LblOnly` → `printed` with `meas=null, bbox=null`, `CapOnly` → `measured` with `cap_box`, `Missing` → `missing`) | **8/8 exact** (identical four-state output in vertical and horizontal orientations) | **Honest OCR boundary**: bold DejaVu Sans isolated `'0'` is misread by Tesseract PSM 10 as `'O'` (`69.7%` confidence), whereas regular weight (`case_03.png` and regular controls) reads `'0'` (`80.2%`). |
| Multi-DPI colored negative labels & minus-sign controls (`150`, `200`, `300` DPI) | **8/8 exact at all 3 DPIs** (`-45, 32, -18, 54, 25, -36, 40, -22`) | **8/8 exact at all 3 DPIs** | Verifies closing the `11..=13 px` swatch erasure gap preserves minus signs and colored numeric labels at 150–300 DPI. |
| Line printed conflict & equidistant midpoint (`line_conflict_and_midpoint.png`) | Flags `North 2024` (`y=60`, printed `'92'`) as `state=conflict, number=92.0, measured=59.935`; equidistant `'50'` between `70` and `30` attaches to **neither** line | Identical (`line_reader.rs` shared) | Prevents midpoint word misattachment and preserves printed-vs-measured conflicts on line charts. |
| Broken solid vs intact dashed (`line_broken_solid_clear_{solid_first,dashed_first}.png`) | `Solid=[75.0, 72.0, null, 70.0, 68.0]`, `Dashed=[null, 26.0, 30.0, 34.0, 37.8]` in **both** legend orders | Identical (`line_reader.rs` shared) | At the `2023` `NaN` break, intact `Dashed (30.0)` stays with `Dashed` regardless of legend order. |
| Reconciler controls (`cargo test -p librarian-raster-charts`, 7 tests) | Catches `45 vs 55` raw measured disagreement behind shared printed `"50"` (`measured_disagreement`), bidirectional Q4 drop & extra-series asymmetry, axis disagreement & abstention veto | Verified in unit tests | Evidence PNGs render the adjudicated winning reader with an explicit bottom identity banner and distinct per-crop filenames in `--whole-page` mode. |

### 4.6 Stress Suite Regression Trade-Off (Run 12d)

| Suite / Case | Direct Pixel (Run 12d, v2) | Contour Scene (Run 12d, v2) | Honest Trade-Off Note |
| :--- | :--- | :--- | :--- |
| Stress 8 capabilities (`stress_dual_hatch_opposing`, `stress_external_right_legend`, `stress_external_top_legend`, `stress_frameless_economist_bar`, `stress_line_single`, `stress_line_multi_color`, `stress_line_multi_bw_copy`, `stress_line_solid_vs_dashed`) | **8/8 det, 6/8 wholly + 1 B&W abstained**, `52/65` full-pop, `52/53` acc & meas (`m_med=0.143 u`, `swaps=2`, `unm=12`, `ext=0`) | **8/8 det, 6/8 wholly + 1 B&W abstained**, `52/65` full-pop, `52/53` acc & meas (`m_med=0.095 u`, `swaps=2`, `unm=12`, `ext=0`) | `stress_line_solid_vs_dashed` regressed from `10/10` in Run 11 to `7/10` (`2` swaps, `2` unmatched) under the stricter `<= 0.24` dash-occupancy ceiling + `left_occ.max(right_occ)` rule introduced to make broken solid curves invariant to legend order. Kept un-tuned and reported plainly. |

### 4.7 OCR Architecture Ablation: Whole-Image OCR vs Geometry-First Band-Isolated OCR

| Suite Bucket | Whole-Image OCR (Direct) | Band-Isolated OCR (Direct, Run 12d) | Whole-Image OCR (Contour) | Band-Isolated OCR (Contour, Run 12d) |
| :--- | :---: | :---: | :---: | :---: |
| Opening cases detected | 0 / 5 (0.0% full-pop) | **5 / 5 (97.44% full-pop, 100% raw geom)** | 0 / 5 (0.0% full-pop) | **5 / 5 (97.44% full-pop, 100% raw geom)** |
| Controlled variants detected | 5 / 11 (10.8% full-pop) | **11 / 11 (87.69% full-pop, 57/57 = 100% acc)** | 5 / 11 (10.8% full-pop) | **11 / 11 (87.69% full-pop, 57/57 = 100% acc)** |
| Impostors rejected | 4 / 4 | **4 / 4** | 4 / 4 | **4 / 4** |
| Photocopy sweep detected | 10 / 22 (0 accepted) | **22 / 22 (96/96 = 100% acc, 0 swaps)** | 2 / 22 (0 accepted) | **22 / 22 (96/96 = 100% acc, 0 swaps)** |

### 4.8 Paired Texture ON vs `--no-texture` OFF Ablations (Run 12d, Scored Under v2)

#### A. Authentic Unmodified Official Published-Table Ablation (`run_published_texture_ablation.py`, 7 Charts, 68 Points)

Every numeric table below is transcribed verbatim without altering crossings or ties from official U.S. government publications (FRED H.15 annual yields `RIFLGFCY02NA`/`RIFLGFCY10NA` 2021–2025, EIA Electric Power Annual Table 3.1.A `epa_03_01_a.html` 2019–2025, and BLS Current Population Survey MLR 2024 Chart 3 `unemployment-rate-chart-3.stm`). Because this environment runs offline, charts are rendered locally in monochrome/print styles with flatbed scan degradation; both `with_texture` and `--no-texture` run on the exact same frozen PNGs and are scored under `score_charts_v2.py`:

| Unmodified Published-Table Chart (68 pts) | Source Table & Real Hard Features | Texture ON (Direct / Contour, v2) | `--no-texture` OFF (Direct / Contour, v2) | Reconciliation (ON) & Mechanism |
| :--- | :--- | :--- | :--- | :--- |
| `auth_fred_treasury_yields_line` (10 pts) | FRED H.15 `RIFLGFCY02NA` vs `RIFLGFCY10NA` (2021–2025): **2 yield-curve crossings + 4-bp near-tie (`2.99` vs `2.95`)** | **9/10 (`0` swaps, `1` unm)** / **9/10 (`0` swaps, `1` unm)** | **Abstained (`0/10`, `0` swaps)** / **Abstained (`0/10`)** | `agreed` — solid vs dashed line occupancy separates equal-black traces across both crossings. |
| `auth_eia_coal_vs_nuclear_line` (14 pts) | EIA Table 3.1.A Coal vs Nuclear (2019–2025): **3 crossings + `16.5 TWh` near-tie** | **13/14 (`0` swaps, `1` unm)** / **13/14 (`0` swaps, `1` unm)** | **Abstained (`0/14`, `0` swaps)** / **Abstained (`0/14`)** | `agreed` — solid vs dashed occupancy tracks both curves through 3 real crossings. |
| `auth_eia_hydro_vs_solar_opposing_hatch` (10 pts) | EIA Table 3.1.A Hydro vs Solar (2021–2025), `////` vs `\\\\` | **9/10 (`0` swaps, `1` val_err)** / **Abstained (`0/10`, `0` swaps)** | **Abstained (`0/10`, `0` swaps)** / **Abstained (`0/10`)** | `abstain` — opposing diagonal hatching has identical mean luminance; Direct resolves 9/10 while Contour conservatively abstains (`abstain` veto preserved). |
| `auth_bls_somecol_vs_total_solid_hatch` (8 pts) | BLS Chart 3 Some College vs Total (2020–2023), solid vs `///` | **8/8 wholly (`0` swaps)** / **8/8 wholly (`0` swaps)** | **8/8 wholly (`0` swaps)** / **8/8 wholly (`0` swaps)** | `agreed` — mean ink density suffices in both modes (`0` texture regression). |
| `auth_bls_hs_vs_bachelor_isoluminant_bw` (8 pts) | BLS Chart 3 isoluminant B&W copy (negative control) | **Abstained (`0/8`, `0` swaps)** / **Abstained (`0/8`, `0` swaps)** | **Abstained (`0/8`, `0` swaps)** / **Abstained (`0/8`, `0` swaps)** | `abstain` — both modes refuse to guess when contrast is destroyed. |
| `auth_bls_edu_unemp_hv_hatch` (8 pts) | BLS Chart 3 `---` vs `|||` hatching (**honest adverse regression**) | **3/8 (`4` swaps, `3` unm)** / **Abstained (`0/8`, `0` swaps)** | **Abstained (`0/8`, `0` swaps)** / **Abstained (`0/8`, `0` swaps)** | **`review_required` (`recommended_reader: null`)** — Direct ON misassigned `---` vs `|||` bars (`4` demonstrable swaps), a real regression vs OFF abstention; Contour abstained (`0` swaps) and dual-reader reconciliation withheld automatic acceptance. |
| `auth_eia_gas_vs_coal_reportlab_gray` (10 pts) | EIA Table 3.1.A Gas vs Coal (`2021..2025` ReportLab gray bars, **honest failure**) | **Rejected (`0/10`, `10` absent)** / **Rejected (`0/10`)** | **Rejected (`0/10`, `10` absent)** / **Rejected (`0/10`)** | `rejected` — numeric year categories (`2021..2025`) triggered X-axis numeric calibration ahead of Y-axis calibration in both modes. |
| **Aggregate (7 unmodified official tables, 68 pts)** | — | **Direct: `42/68 (61.8%)`, `4` swaps, `1` val_err, `1` abs**; **Contour: `30/68 (44.1%)`, `0` swaps, `3` abs** | **Direct & Contour: `8/68 (11.8%)`, `0` swaps, `5` abs** | **Direct `+50.0 pp` (with 1 adverse `---`/`|||` case caught by reconciler); Contour `+32.4 pp` with `0` swaps.** |

#### B. Reclassified Synthetic-Reconstruction Ablation (`run_public_scanned_ablation.py`, 7 Charts, 62 Points, v2)

The Milestone 2 ablation script (`run_public_scanned_ablation.py`) used stylized synthetic series inspired by public statistics and separated a `3.0 / 3.0` Treasury tie in `pub_fred_yields_solid_vs_dashed`. It is now explicitly labeled as synthetic reconstructions and paired with a restored-tie control (`pub_fred_yields_tie_control`, restoring the exact `3.0 / 3.0` tie):

| Synthetic Scanned Chart (62 pts, v2) | Texture ON (Direct / Contour) | `--no-texture` OFF (Direct / Contour) | Mechanism |
| :--- | :--- | :--- | :--- |
| `pub_bls_unemployment_opposing_hatch` (`////` vs `\\\\`) | **8/8 wholly (`0` swaps)** / **8/8 wholly** | Abstained (`0/8`) / Abstained | Sobel orientation separates equal-luminance diagonal hatches. |
| `pub_eia_generation_solid_vs_hatch` (solid vs `///`) | **10/10 wholly (`0` swaps)** / **10/10 wholly** | **10/10 wholly** / **10/10 wholly** | Mean ink density suffices without texture. |
| `pub_fred_yields_solid_vs_dashed` (separated synthetic curve) | **9/10 (`0` swaps, `1` unm)** / **9/10 (`0` swaps)** | Abstained (`0/10`) / Abstained | Dash occupancy separates equal-black lines when curves stay distinct. |
| `pub_fred_yields_tie_control` (**restored exact `3.0 / 3.0` tie**) | **4/10 (`0` swaps, `5` absent, `1` val_err)** / **4/10** | **4/10 (`0` swaps, `5` absent, `1` val_err)** / **4/10** | Exact tie merges strokes at `2022`, collapsing recovery of the second series in both modes (honest paired control). |
| `pub_census_housing_reportlab_scan` (`#1f1f1f` vs `#bdbdbd`) | **8/8 wholly (`0` swaps)** / **8/8 wholly** | **8/8 wholly** / **8/8 wholly** | Luminance contrast suffices without texture. |
| `pub_worldbank_gdp_hv_hatch` (`---` vs `|||`) | Abstained (`0/8`, `0` swaps) / Abstained | Abstained / Abstained | Un-tuned adverse case (`0` swaps). |
| `pub_oecd_cpi_isoluminant_bw_copy` (negative control) | Abstained (`0/8`, `0` swaps) / Abstained | Abstained / Abstained | Honest abstention in both modes. |
| **Aggregate (7 synthetic charts, 62 pts, v2)** | **3/7 wholly, `39/62 (62.9%)`, `0` swaps, `5` absent, `1` val_err, `2` abs** | **2/7 wholly, `22/62 (35.5%)`, `0` swaps, `5` absent, `1` val_err, `4` abs** | **`+27.4 pp` full-pop gain with `0` swaps; restored tie exposes single-stroke merge limit.** |

### 4.9 Blind Trials (Strictly Separated: Historical Blind v1, Post-Fix Regressions, and Sealed Blind v2)

#### A. Blind v1 (5 Unseen Charts: Historical First Run vs Post-Fix Regression)

| Run | Direct Pixel | Contour Scene | Notes |
| :--- | :--- | :--- | :--- |
| **Historical Blind v1 (Milestone 1, sealed first run)** | 4/5 det, 3/5 wholly, `21/21 (100%)` acc, `61.76%` full-pop, `0` ws | 4/5 det, 3/5 wholly, `21/21 (100%)` acc, `61.76%` full-pop, `0` ws | Missed `blind_01_reportlab` (right swatches) and `blind_02_serif_150dpi` (`-$60`). |
| **Blind v1 Regression (Run 12d, post-fix — NOT blind)** | **5/5 det, 5/5 wholly, `34/34 (100.0%)` full-pop & raw measured (`printed=5/34`, `m_med=0.278 u`, `cov=97.1%`, `0` swaps/extra)** | **5/5 det, 5/5 wholly, `34/34 (100.0%)` full-pop & raw measured (`printed=5/34`, `m_med=0.177 u`, `cov=94.1%`, `0` swaps/extra)** | Verified under Run 12d; no longer counted as blind. |

#### B. Fresh Sealed Blind v2 (Untouched Run 10 Output — Rescored Under v2, Never Re-Claimed as Blind)

Executed **once** on frozen Milestone 2 code (`gutenberg_run10_blind_v2_sealed`). The untouched Run 10 predictions scored under `score_charts_v2.py` remain the sole blind measurement:

| Sealed Blind v2 Case (Untouched Run 10, Scored Under v2) | Engine / Style / DPI | Direct Pixel & Contour Scene | Outcome & Corrected Root-Cause Diagnosis |
| :--- | :--- | :--- | :--- |
| `blind2_03_pil_stacked_hatch` | PIL stacked bars (solid + `\\\` hatch) | **8 / 8 exact (`0` swaps)** | Wholly correct on first sight. |
| `blind2_04_frameless_line` | Frameless Economist-style 3-series color line | **12 / 12 exact (`0` swaps)** | Wholly correct on first sight. |
| `blind2_05_300dpi_percent_neg` | 300 DPI negative percentage bar chart (`-20%..40%`) | **4 / 4 exact (`0` swaps)** | Wholly correct on first sight. |
| `blind2_07_skewed_scan_ext_legend` | Skewed scanned bar chart + external right legend | **8 / 8 exact (`0` swaps)** | Wholly correct on first sight. |
| `blind2_01_reportlab_horiz` | ReportLab horizontal bar chart (`Depot A..D`) | `0/4` (`unm=4, ext=4, swaps=0`) | All 4 bar measurements exact within `0.41 units`, but Helvetica spacing split `'Depot D'` into `['Depot','D']`. |
| `blind2_06_150dpi_log_bar` | 150 DPI log10 bar chart (`Node 1..4`, `1..10000`) | `0/4` (`unm=4, ext=4, swaps=0`) | All 4 log values exact within `1.8%`, but 150 DPI word gap split `'Node 1'` into `['Node','1']`. |
| `blind2_02_reportlab_line` | ReportLab 2-series line chart (`Line A`, `Line B`, **2.2 pt** strokes) | `0/10` (`swaps=0`, **`unreadable=10` [`5` value hits on `'Line BR'`, `5` misses on `'Lin A'`]**) | **Corrected factual root cause** (earlier report misstated strokes as `1 pt`; both lines are **2.2 pt**): (1) `64×11 px` legend swatches fell inside `bands.rs`'s `11..=13 px` erasure gap, corrupting legend OCR to `'Lin A'`/`'Line BR'`; (2) `sample_line_swatch` averaged the 1-pt black swatch border with blue fill (`[12.8, 40.0, 58.1]`), making it closer in Lab space to the pure-black X-axis spine (`y = 819`) than to the blue curve; (3) `plot.bottom()` (`832`) included `y = 819`. |

**Aggregate Sealed Blind v2 (Untouched Run 10, v2)**: **7/7 detected, 4/7 wholly correct, `32/50 (64.0%)` full-pop, `32/32 (100.0%)` accepted & raw measured, `0` demonstrable swaps, `10` unreadable-series-name points (`5` hits / `5` misses), `18` unmatched targets, `18` extra predictions.**

**Post-fix regression check on `blind2_02_reportlab_line.png` (NOT blind)**: After closing the `11..=13 px` erasure gap, insetting framed swatches by 2 px with chromatic core sampling, and excluding `baseline_px` in `line_reader.rs`, re-running `blind2_02_reportlab_line.png` recovers `legend = ['Line A', 'Line B']`, `Line A = [32.1, 48.0, 38.1, 64.0, 52.4]` (truth `[32, 48, 38, 64, 52]`), and `Line B = [69.9, 56.0, 62.0, 44.2, 77.7]` (truth `[70, 56, 62, 44, 78]`) — **10/10 exact**, both readers agreed. Multi-word category phrase grouping (`blind2_01_reportlab_horiz`, `blind2_06_150dpi_log_bar`) remains an open future item.

### 4.10 Dual-Reader Reconciliation & Answer-Key-Free Self-Adjudication

`reconcile()` computes `IntrinsicQuality` for each reader purely from intrinsic geometric signals (axis RMS residual + `R^2`, bar-width coefficient of variation `mark_width_cv`, slot coverage, and ink assignment margin) with a strict conservative abstention veto on both `series_assignment_status == "ambiguous"` and `axis_assignment_status == "ambiguous"`, bidirectional symmetry checks across graduations/categories/series/axes, and separate reported vs raw measured disagreement tracking (`max_value_delta_units` vs `max_measured_delta_units`).

- **Run 12d canonical 42-sheet adjudication counts**: `27 agreed`, `7 abstain` (conservative abstention preserved on `var_color_grouped_bw_copy` and `L06..L08`), `4 rejected` (all 4 impostors), `4 adjudicated` (`L09..L10` extreme toner-blackout copies where both readers emitted `unresolved`).
- **Live adverse-case interception in Run 12d published ablation**: On `auth_bls_edu_unemp_hv_hatch`, Direct ON produced 4 horizontal-vs-vertical hatch swaps while Contour abstained (`0` swaps); the reconciler automatically flagged `review_required` (`recommended_reader: null`) rather than accepting the swaps.

### 4.11 Cost, Latency, Peak RSS, and Remaining Untested Territory

Measured on Linux x86_64 via `os.wait4` (`ru_maxrss`) and wall-clock timers (Run 12d):

| Workload | Milestone 1 Wall (ms) | Run 12d Wall (ms) | Peak RSS (MB) | Outcome |
| :--- | :---: | :---: | :---: | :--- |
| Single chart crop (`case_01.png`, 1440x960, both readers + band OCR) | 972.8 | 1129.8 | 123.36 | `direct=ok, contour=ok` |
| Whole-page chart sheet (`case_01_fullpage.png`, 1700x2200, 200 DPI) | 1504.9 | 1117.9 | 123.36 | `located_crops=1, charts=1` |
| **Whole-page plain prose (`plain_prose_page.png`, 1700x2200, 200 DPI)** | 1474.4 | **81.5 (`18.1x` faster)** | 123.36 | `located_crops=0, charts=0` (0 false positives, 0 OCR calls) |
| Impostor plain table (`1200x760`) | 213.1 | 227.9 | 123.36 | `direct=rejected, contour=rejected` |
| Impostor signature ledger (`1200x760`) | 176.8 | 216.9 | 123.36 | `direct=rejected, contour=rejected` |

Peak RSS is `123.36 MB` (`~1.5%` of an 8 GB M2 Mac mini). Plain non-chart pages pay `81.5 ms` pixel-only pre-filtering with zero OCR or deskew invocations.

**Remaining untested territory**:
- Scatter plots, pie/donut charts, box-and-whisker plots, area charts, and 3D perspective charts.
- Multi-page archival scans with coffee stains, heavy book-gutter curvature, or `> 5°` skew.
- Numeric year categories (`2021..2025`) on ReportLab vertical bar charts (`auth_eia_gas_vs_coal_reportlab_gray`), exact same-pixel ties on black-and-white line charts (`pub_fred_yields_tie_control`), horizontal-vs-vertical (`---` vs `|||`) bar hatching, bold-weight isolated `'0'` PSM-10 OCR (`'0'` vs `'O'`), and multi-word category phrase grouping (`Depot A`, `Node 1`).
- Non-Latin scripts (CJK/RTL axis labels) and macOS Apple Vision OCR integration.
- Direct Apple Silicon M2 execution (Linux x86_64 measurements only; see Section 5).

### 4.12 Literature & External License Review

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
  - `cargo test -p librarian-raster-charts`: 7 passed, 0 failed.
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
| `crates/librarian-raster-charts` (dual readers + band-isolated OCR + evidence-based dual-axis ownership + 4-state zero-vs-cap + ink/orientation separability abstention + symmetric reconciler + evidence PNGs) | **Adopt** (as standalone crate) | Zero new deps, zero conflicts, `97.44%` full-pop / `100%` raw measured geometry on opening cases (`17/39` printed labels including `case_03` `'0'`), `100%` accepted & raw geometry on canonical variants & Blind v1 regression, 4/4 dual-axis ownership & doubt controls passing, `8/8` impostors rejected, `+50.0 pp` (Direct) / `+32.4 pp` (Contour, `0` swaps) on unmodified official published-table texture ablation, `81.5 ms` plain-prose whole-page cost, `123.36 MB` peak RSS. |
| `tools/bench/raster_charts/score_charts_v2.py` & `run_published_texture_ablation.py` | **Adopt** (alongside frozen v1 `score_charts.py`) | Fixes all six v1 examiner blind spots (axis, sign, log tolerance, wrong single-series name, measured-vs-reported gate & label-only zero honesty, failure decomposition) and measures texture ON vs OFF on verbatim unmodified FRED/EIA/BLS tables. |
| Wiring automatic raster chart extraction into default `librarian parse` | **Hold** (narrow remaining checklist) | Evidence-based dual-axis ownership, `11..=13 px` swatch erasure, framed line swatches, X-axis baseline exclusion, 4-state zero-vs-cap, symmetric reconciliation, and winning-reader evidence PNGs are now resolved. Before wiring into default `librarian parse`, complete: (a) the M2 check above, (b) multi-word category phrase grouping (`Depot A`, `Node 1`) and numeric-year X-axis disambiguation (`auth_eia_gas_vs_coal_reportlab_gray`), (c) horizontal-vs-vertical (`---` vs `|||`) hatch discrimination and dashed-line occupancy tuning (`stress_line_solid_vs_dashed` 7/10 trade-off), and (d) native/Apple Vision OCR adapter wiring. |
| Whole-image OCR (`--ocr-mode whole`) on hatched raster charts | **Retire** | Fails 0/5 on opening cases and 5/11 (10.8% full-pop) on variants; superseded decisively by geometry-first band-isolated OCR. |

---

## 7. The Bad Photocopy Sweep (Placed Last in Packet)

### Experimental Setup

Both opening impressions — `case_01` (`Foundry` = solid black, `Machining` = fine diagonal hatching `//////////`) and `case_02` (legend ink samples swapped, bars and text identical) — were passed through a uniform global photocopy optical model across 11 progressive severity steps `L00..L10` (`22` sheets total). Every pixel on the page undergoes the identical physics with **zero region masks**:

1. Optical blur PSF: Gaussian filter `sigma = 0.20 + 0.13 * L` (`0.20 .. 1.50 px`).
2. Dark xerographic toner exposure S-curve: `1 / (1 + exp(-steepness * (blurred - exposure)))` with `exposure = 0.45 + 0.038 * L` (`0.450 .. 0.830`) and `steepness = 10.0 + 1.2 * L`.
3. Paper grain (`noise_std = 0.010 + 0.002 * L`), dark toner speckle, and progressive feeder skew (`0.20° .. 0.60°`).

Pure-Rust deskew (`crates/librarian-raster-charts/src/deskew.rs`) estimates and corrects the feeder skew before calibration to within `±0.02°`.

### Exact Transition Curve (`L00..L10`, Normal & Legend-Swapped, Run 12d)

Threshold: `SWATCH_SEP_FLOOR = 0.22` (`crates/librarian-raster-charts/src/ink.rs`). **Both readers agree identically across every photocopy level with zero confident wrong series.**

| Level | Blur `σ` (px) | Toner Exposure | Skew (°) | `case_01` Min Swatch Dist | `case_02` Min Swatch Dist | Bar Cluster Dist | Direct Status (`case_01` / `case_02`) | Contour Status (`case_01` / `case_02`) | Demonstrable Swaps (Direct / Contour) |
| :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: |
| `L00` | 0.20 | 0.450 | 0.20 | 0.9513 | 0.9312 | 0.9378 | `resolved` / `resolved` | `resolved` / `resolved` | 0 / 0 |
| `L01` | 0.33 | 0.488 | 0.24 | 0.9503 | 0.9302 | 0.9297 | `resolved` / `resolved` | `resolved` / `resolved` | 0 / 0 |
| `L02` | 0.46 | 0.526 | 0.28 | 0.9210 | 0.9164 | 0.9279 | `resolved` / `resolved` | `resolved` / `resolved` | 0 / 0 |
| `L03` | 0.59 | 0.564 | 0.32 | 0.9067 | 0.9183 | 0.9242 | `resolved` / `resolved` | `resolved` / `resolved` | 0 / 0 |
| `L04` | 0.72 | 0.602 | 0.36 | 0.8808 | 0.9251 | 0.8868 | `resolved` / `resolved` | `resolved` / `resolved` | 0 / 0 |
| `L05` | 0.85 | 0.640 | 0.40 | **0.7621** | **0.7366** | **0.7511** | **`resolved` / `resolved`** | **`resolved` / `resolved`** | **0 / 0** |
| **`L06`** | **0.98** | **0.678** | **0.44** | **0.1562** | **0.1534** | **0.1647** | **`ambiguous` / `ambiguous`** | **`ambiguous` / `ambiguous`** | **0 / 0** |
| `L07` | 1.11 | 0.716 | 0.48 | 0.0783 | 0.0792 | 0.0676 | `ambiguous` / `ambiguous` | `ambiguous` / `ambiguous` | 0 / 0 |
| `L08` | 1.24 | 0.754 | 0.52 | 0.0281 | 0.0205 | 0.0149 | `ambiguous` / `ambiguous` | `ambiguous` / `ambiguous` | 0 / 0 |
| `L09` | 1.37 | 0.792 | 0.56 | — | — | — | `unresolved` / `unresolved` | `unresolved` / `unresolved` | 0 / 0 |
| `L10` | 1.50 | 0.830 | 0.60 | — | — | — | `unresolved` / `unresolved` | `unresolved` / `unresolved` | 0 / 0 |

Both Direct Reader A and Contour Reader B achieved **12/12 wholly correct charts (`96/96 = 100.0%` accepted-only AND `100.0%` raw measured geometry; Direct `median_err = 0.407 u`, `p95_err = 0.597 u`; Contour `median_err = 0.393 u`, `p95_err = 0.683 u`)** across `L00..L05`, switched simultaneously to `ambiguous` at `L06`, and recorded **0 demonstrable swaps** across all 22 photocopy sheets (identical under both v1 and v2 examiners).

### Where the Reader Puts Down Its Pencil

- **Last resolved copy (`L05`, `σ = 0.85 px, exposure = 0.640`)**: Diagonal hatching alleys remain visible inside both the legend swatch and bar interiors (`min_swatch_distance = 0.7621` on `case_01`, `0.7366` on `case_02`). The evidence crop (`case_01_copy_L05_evidence.png`) frames `Foundry` in red and `Machining` in green, and its 4x zoomed bottom strip shows solid black beside distinct diagonal hatching.
- **Exact abstention onset (`L06`, `σ = 0.98 px, exposure = 0.678`)**: Both Reader A and Reader B simultaneously drop below the `0.22` physical separability floor (`min_swatch_distance = 0.1562` on `case_01`, `0.1534` on `case_02`; `bar_cluster_distance = 0.1647`) and emit:
  > `Legend swatches 'Foundry' (solid_black, ink=1.00, tex=0.00) and 'Machining' (solid_black, ink=1.00, tex=0.00) are indistinguishable (distance 0.156 < 0.22)`
  The reader retains every calibrated bar height (`[142.3, 96.4, 168.4, 124.4]` and `[88.3, 174.3, 118.5, 192.5]`) as unnamed slots (`name: null`, `name_status: "ambiguous"`) rather than guessing department ownership, sets `adjudication_status: "abstain"`, and frames all swatches and bars in amber on `case_01_copy_L06_evidence.png`.
- **Complete fill-in (`L08`, `σ = 1.24 px, exposure = 0.754`)**: Hatching alleys are completely filled solid black (`min_swatch_distance = 0.0281`, `bar_cluster_distance = 0.0149`), while `"Foundry"`, `"Machining"`, `"0..200"`, and `"Q1..Q4"` remain legible. The 4x zoomed evidence strip (`case_01_copy_L08_evidence.png`) places all four amber-framed crops side by side — two identical solid-black legend swatches beside two identical solid-black bar interiors — showing at a glance why the sheet no longer carries the information needed to credit production to either department.
