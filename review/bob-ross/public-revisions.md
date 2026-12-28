# Public Revision Visual Comparison Audit (`LBR-28-02`)

**Branch:** `bob-ross/images-and-vision`  
**Target commit evaluated:** `6205377c2055ba44e144cb6ef17103149f56a18b` (`crates/librarian-native/src/studio/comparison/mod.rs`)  
**Historical baseline compared:** `51e34a82a2454c6562d92938b06880a8cf405748` (pre-`f9655dbedf89581046ca9fd34b2dd8787268a3dc`)  
**Frozen independent answer key SHA-256 (recorded before first Librarian run):**  
`ceef46076332ae581600de8aff004ea84b361d2688933b36149739a847a65252`

---

## 1. Best Original/Revision Pair and Direct Replay Recipe for Root

The strongest authentic public original/revision pair found is **Caltrans Standard Plan `A76BN` (2024 original) vs `RSP A76BN` (April 2025 revision)** (`N1_caltrans_A76BN`).

- **Why this pair leads:** 98.7% of the engineering sheet is pixel-identical across both Poppler (`pdftoppm 24.02.0`) and MuPDF (`mutool 1.23.10`) at 200 DPI, including the concrete barrier `PLAN` and `ELEVATION` linework, `GENERAL NOTES`, and the circular P.E. seal (`Stanley P. Johnson, C57793` — 0 differing pixels on both renderers). Against that stable artwork, the April 2025 revision makes surgical, small, consequential engineering edits:
  1. Five small `"RSP"` callout stamps added inside existing circular detail bubbles (`8.6 × 3.6 pt` to `15.8 × 8.3 pt`: `ES-6A` and `ES-6D` in `PLAN`; `ES-6A`, `ES-6D`, and `ES-7M` in `ELEVATION`).
  2. Two pure-vector mechanical hardware edits with no accompanying text: drawn hex nuts and washers added to the anchor bolts at the pole baseplate (`12.2 × 6.5 pt`) and bottom anchorage plate (`12.2 × 5.4 pt`).
  3. One extreme-corner micro plot-date stamp (`7-1-24` → `11-12-24`, `13.7 × 2.2 pt`, `15.1 pt` from the right page edge).
  4. Three edge/margin revisions: far-left printed book page number `62` removed (`x ∈ [21.2, 28.4] pt`), top-margin `© 2025 California Department of Transportation / All Rights Reserved` added, and bottom-right `Return to Table of Contents` (flattened red ink + `/Subtype /Link` annotation) removed, alongside title-block approval date (`September 20, 2024` → `April 21, 2025`), `TO ACCOMPANY PLANS DATED`, `NOTES` 1–2 casing updates, and supersession notice.
- **What `6205377` does on `N1_caltrans_A76BN` (unshifted):** `17 / 17` expected marks are detected and tightly localized in both directions (`added ↔ removed` symmetrically: `19 added / 13 removed / 32 changed` forward; `13 added / 19 removed / 32 changed` reverse), with `0` false-positive regions across all 4 pixel-identical region controls (`A76BN_R01`–`R04`).
- **What breaks when the same verified sheet is shifted or cropped:** Applying a `(+8, +5) pt` translation aligns accurately (`align = (+8.04, +4.95) pt`, `0` false positives on all 4 controls, `5/5` `"RSP"` bubbles preserved), **but** drops both anchor-bolt nut graphics and the `2.2 pt` corner plot date (`14/17` localized) via 3×3 envelope shrinkage plus `MAX_REGIONS = 64` eviction, leaves `Visual.right_bbox` and `VisualRegion.right_blocks` unshifted by `(-8.04, -4.95) pt`, fails to trigger alignment at all on pure horizontal shifts (`dx = +4, +8 pt`) or JPEG Q=55 recompressed shifts (`D2c`, `D2d`), and on a border-cropped sheet (`D1c`) silently erases `"Return to Table of Contents"` (`993 → 197 → 0 px` at `dy = 0 → +6 → +9 pt`) outside `overlap_bounds` with no unexamined-area warning.

### Direct Replay Recipe (Fresh Project Paths)

```bash
# 1. Fetch authentic public Caltrans PDFs and verify SHA-256 digests
mkdir -p /tmp/lbr2802_replay && cd /tmp/lbr2802_replay
curl -fsSL -o caltrans_2024_original.pdf \
  "https://dot.ca.gov/-/media/dot-media/programs/design/documents/2024-standard-plans-locked-a11y.pdf"
curl -fsSL -o caltrans_2025_revised.pdf \
  "https://dot.ca.gov/-/media/dot-media/programs/design/documents/2024__entire_revised_std_plans_80sheets-a11y_locked.pdf"
sha256sum caltrans_2024_original.pdf caltrans_2025_revised.pdf
# Expect:
#   d5a1ec1c3a80aab0d146b75e9a068f3b3f553352899023ca6fdd72c19c5f5f3f  caltrans_2024_original.pdf
#   ebfbdf413dae4bc39602e276cc2f3e25450939984abb4289884bc8c0cd87da43  caltrans_2025_revised.pdf

# 2. Extract physical page 86 (printed page 62, A76BN) and physical page 20 (RSP A76BN) losslessly
qpdf --empty --pages caltrans_2024_original.pdf 86 -- A76BN_2024.pdf
qpdf --empty --pages caltrans_2025_revised.pdf  20 -- A76BN_2025.pdf

# 3. Rip into fresh projects and compare in both directions (replace LIBRARIAN and LIB_DIR)
"$LIBRARIAN" --library "$LIB_DIR" rip A76BN_2024.pdf -o project-A --json
"$LIBRARIAN" --library "$LIB_DIR" rip A76BN_2025.pdf -o project-B --json
"$LIBRARIAN" --library "$LIB_DIR" --json studio compare project-A project-B > compare_AB.json
"$LIBRARIAN" --library "$LIB_DIR" --json studio compare project-B project-A > compare_BA.json

# 4. Unrelated Publisher #2 (zero extraction, raw untouched 4-page IRS Form W-4 PDFs)
curl -fsSL -o fw4--2024.pdf "https://www.irs.gov/pub/irs-prior/fw4--2024.pdf"
curl -fsSL -o fw4--2025.pdf "https://www.irs.gov/pub/irs-prior/fw4--2025.pdf"
"$LIBRARIAN" --library "$LIB_DIR" rip fw4--2024.pdf -o project-W4-2024 --json
"$LIBRARIAN" --library "$LIB_DIR" rip fw4--2025.pdf -o project-W4-2025 --json
"$LIBRARIAN" --library "$LIB_DIR" --json studio compare project-W4-2024 project-W4-2025 > compare_W4_AB.json
"$LIBRARIAN" --library "$LIB_DIR" --json studio compare project-W4-2025 project-W4-2024 > compare_W4_BA.json
```

Note on Caltrans AES-256 owner locks: both raw Caltrans books carry an empty-user-password AES-256 owner lock (`copy:no`). Direct `librarian rip` on the raw untouched 80-page `caltrans_2025_revised.pdf` succeeded (`rc=0`, `80` pages, `47,193` words, `388` blocks, `13.7 s`). Single-page `qpdf` extraction was used only to pair individual physical pages from the 655-page and 80-page books for `studio compare`, and every extracted page rendered with `0` differing pixels against its parent book at 200 DPI under MuPDF.

---

## 2. Pre-Run Hypotheses and Falsification Criteria

Recorded in `answer_key.json` (`ceef46076332ae581600de8aff004ea84b361d2688933b36149739a847a65252`) before any Librarian binary was invoked:

| ID | Pre-run hypothesis | Falsification criterion | Outcome |
| :--- | :--- | :--- | :--- |
| `H1` | Nonzero `(dx, dy)` leaves `Visual.right_bbox` and `VisualRegion.bbox` in left-page coordinates (`mod.rs:685-696, 770-776`) and queries `right_map` with unshifted `rect`, sending reviewers to wrong coordinates or wrong/empty `right_blocks`. | Disproved if `right_bbox` tracks the shift within `<= 2 pt` and `right_blocks` matches the shifted right-page blocks on `D1` and `D3`. | **Confirmed** (`right_bbox == left_bbox` on every shifted pair; on `D3_w4_p3_shift`, `p1-e0` returned `right_blocks=[]` and unrelated `p1-e5` leaked into `right_blocks`). |
| `H2` | `overlap_bounds(w, h, dx, dy)` silently discards edge strips of width `|dx|` and height `|dy|` with no unexamined-area warning; marks crossing the strip vanish. | Disproved if edge marks inside the strip remain detected or if excluded strips are reported in JSON. | **Confirmed** (`D1c` `"Return to Table of Contents"` fell `993 → 975 → 197 → 0 px` at `dy = 0 → +3 → +6 → +9 pt` with zero warning). |
| `H3` | On shifted pages, `SHIFT_ENVELOPE_TOL = 48` (3×3 min/max envelope) and `changed < 3` suppress genuine small marks near existing linework or thin glyphs. | Disproved if 100% of tiny marks survive nonzero shift on `D1` and `D3`. | **Confirmed** (on `D1_dx+8_dy+5`, `C06` top nuts `204 → 23 px`, `C07` bottom nuts `149 → 56 px` split below cap, `C08` `7-1-24→11-12-24` `71 → 6 px`; on `D3`, header `4→5` shrank `46 → 3+4 px` on the discard cliff). |
| `H4` | `MAX_REGIONS = 64` (sorted by `changed_pixels` descending) evicts small high-value marks on dense multi-edit pages (`N6` IRS W-4 p. 4, `S34`, `S31`). | Disproved if `omitted_regions == 0` or no sentinel mark is evicted. | **Confirmed** (on raw unmodified `N6` IRS W-4 p. 4, `omitted_regions = 766` evicted `Form W-4 (2024→2025)` completely in both directions). |
| `H5` | `A→B` vs `B→A` on shifted/edge pairs may exhibit asymmetric localization, non-exchanged roles, or asymmetric misses. | Disproved if all pairs show symmetric `(-dx, -dy)`, exact `added ↔ removed` exchange, and matched block sets. | **Partially confirmed** (unshifted `N1`/`N5` are 100% symmetric; shifted `D1_dx+8_dy+5` had symmetric `(-dx,-dy)` but `omit = 47 vs 48` and `C12` approval date switched `changed` vs `added`; `D1c_dx-8` missed `62` only in reverse). |
| `H6` | Pure shift (`D2a`), JPEG Q=55 recompression (`D2b`, `D2c`), and publisher re-plot stroke-weight variation (`S34`/`S31` P.E. seal, `S1` text) emit false-positive regions and fail `rendering_noise_only`. | Disproved if `D2a/b/c` emit 0 substantive regions and `S34`/`S31`/`S1` controls stay clean. | **Confirmed** (`D2a`: `226` regions, `noise=false`; `D2b`: `106` regions; `D2c`: `317` regions because alignment rejected shift; `S34`/`S31`/`S1` collapsed their outer border into a single `766.0 × 495.7 pt` whole-page box). |

---

## 3. Frozen Source Register (Two Unrelated Publishing Systems)

### 3.1 Authentic Publisher PDFs

| Source ID | Publisher & Publishing System | Public URL | Revision Date | Pages | Bytes | SHA-256 |
| :--- | :--- | :--- | :--- | ---: | ---: | :--- |
| `caltrans_2024_book` | Caltrans — MicroStation / ProjectWise InterPlot Organizer CONNECT Ed. `10.00.02.29`; Adobe PDF Library `15.0.7` (AES-256 owner-locked) | `https://dot.ca.gov/-/media/dot-media/programs/design/documents/2024-standard-plans-locked-a11y.pdf` | 2024-09-20 | 655 | 127,398,948 | `d5a1ec1c3a80aab0d146b75e9a068f3b3f553352899023ca6fdd72c19c5f5f3f` |
| `caltrans_2025_revised` | Caltrans — MicroStation / ProjectWise InterPlot Organizer CONNECT Ed. `10.00.02.29`; Adobe PDF Library `15.0.7` (AES-256 owner-locked) | `https://dot.ca.gov/-/media/dot-media/programs/design/documents/2024__entire_revised_std_plans_80sheets-a11y_locked.pdf` | 2025-04-21 | 80 | 19,769,054 | `ebfbdf413dae4bc39602e276cc2f3e25450939984abb4289884bc8c0cd87da43` |
| `irs_fw4_2024` | IRS (U.S. Treasury) — Designer 6.5 / Adobe AcroForm (unlocked) | `https://www.irs.gov/pub/irs-prior/fw4--2024.pdf` | 2024 | 4 | 150,913 | `e60e3af7512073bffbd7ef3c4f3a2fc9593d2aed2e420718d4ccf17659e2c3ed` |
| `irs_fw4_2025` | IRS (U.S. Treasury) — Designer 6.5 / Adobe AcroForm (unlocked) | `https://www.irs.gov/pub/irs-prior/fw4--2025.pdf` | 2025 | 4 | 152,188 | `94fa236f26c1a6dbbdeb40b8bd8870793e7a5be0f74ead3c2799d2b0961be68a` |

Caltrans publisher index: `https://dot.ca.gov/programs/design/april-2025-ccs-standard-plans-and-standard-specifications`

### 3.2 Natural Sheet Pairs and Single-Page Lossless Extracts

All Caltrans sheets have raw `MediaBox = CropBox = [0, 0, 612, 792] pt`, `/Rotate 270`, displayed crop `792.0 × 612.0 pt`, independently rendered at `200 DPI` (`2200 × 1700 px`) with both `pdftoppm 24.02.0` and `mutool 1.23.10`. All IRS W-4 sheets have raw `MediaBox = CropBox = [0, 0, 611.976, 791.968] pt`, `/Rotate 0`, displayed crop `611.976 × 791.968 pt`, independently rendered at `200 DPI` (`1700 × 2200 px`) with both renderers. Single-page `qpdf` extracts rendered with `0` differing pixels against their parent book at 200 DPI MuPDF.

| Pair ID | Left Source (Phys. p. / Printed / Sheet ID / Date) | Right Source (Phys. p. / Sheet ID / Date) | Extract SHA-256 (L / R, first 16 hex) | Annotations vs Flattened Ink | Lineage & Page Coverage Annotated |
| :--- | :--- | :--- | :--- | :--- | :--- |
| `N1_caltrans_A76BN` | `caltrans_2024_book` p. 86 / printed `62` / `2024 STANDARD PLAN A76BN` / `2024-09-20` | `caltrans_2025_revised` p. 20 / `RSP A76BN` / `2025-04-21` | `09c857c570f23626` / `4dfaa0d1b26a9f45` | L: 1 `/Link` over flattened red `"Return to Table of Contents"`; R: none. All drawing marks flattened vector ink. | Right explicitly supersedes `A76BN` p. 62; 98.7% identical CAD geometry. **100% of page inspected** (17 changes + 4 controls). |
| `N2_caltrans_S34` | `caltrans_2024_book` p. 512 / printed `488` / `2024 STANDARD PLAN S34` / `2024-09-20` | `caltrans_2025_revised` p. 57 / `RSP S34` / `2025-04-21` | `1b07a176fbac23b3` / `512c939cdbda43ca` | L: 1 `/Link` (`12134 0 R`) over `"Return to Table of Contents"`; R: none. | Root's named lead: right explicitly supersedes `S34` p. 488. **~30% localized items** (6 sentinel changes + re-plot P.E. seal control; interior details locally respaced). |
| `N3_caltrans_S31` | `caltrans_2024_book` p. 509 / printed `485` / `2024 STANDARD PLAN S31` / `2024-09-20` | `caltrans_2025_revised` p. 55 / `RSP S31` / `2025-04-21` | `31dc1e7a57aee816` / `f8964aca723fbdef` | L: 1 `/Link` over `"Return to Table of Contents"`; R: none. | Right supersedes `S31` p. 485; main cantilever table & diagrams naturally shifted `(-0.36, -10.44) pt` upward with real callout change `S2 → RSP S109`. **~25% explicitly itemized** (4 marks + 1 re-plot control). |
| `N4_caltrans_S1` | `caltrans_2024_book` p. 487 / printed `463` / `2024 STANDARD PLAN S1` / `2024-09-20` | `caltrans_2025_revised` p. 1 / `S1 (CANCELED BY ERRATA NO. 24-2)` / `2025-04-21` | `c4f20dc9a8977b5c` / `0d8163203bc15403` | L: 1 `/Link`; R: none (`/Contents` is a multi-stream array; diagonal `CANCELED` stamp is **flattened vector ink**, confirmed re-export). | Identical `S1` sheet overprinted with cancellation stamp + subtle re-export anti-aliasing. **100% of page inspected** (3 changes + 1 re-export control). |
| `N5_irs_w4_p3` | `irs_fw4_2024` p. 3 / `Page 3` / `Form W-4 (2024)` / `2024` | `irs_fw4_2025` p. 3 / `Page 3` / `Form W-4 (2025)` / `2025` | `0e987303083ecc88` / `65b9a6054b27df1a` | L & R: 11 matching empty `/Widget` form fields; all text and pencil icons flattened. | Successive official IRS Form W-4; 99.97% pixel-identical (`0.030%` diff at 200 DPI MuPDF). **100% of page inspected** (3 logical changes + 3 controls). |
| `N6_irs_w4_p4` | `irs_fw4_2024` p. 4 / `Page 4` / `Form W-4 (2024)` / `2024` | `irs_fw4_2025` p. 4 / `Page 4` / `Form W-4 (2025)` / `2025` | `626c368d83159793` / `4aa19e633fb52d4d` | L & R: flattened lookup tables. | Successive official IRS Form W-4 lookup tables (`>100` changed cells). **Header sentinel + overflow count annotated.** |
| `N7_irs_w4_full_raw` | Raw `irs_fw4_2024.pdf` (4 pp., untouched) | Raw `irs_fw4_2025.pdf` (4 pp., untouched) | Parent SHA-256 above | Full AcroForm (same as `N5`/`N6` on pp. 3–4). | End-to-end verification on raw untouched public PDFs with zero `qpdf` preprocessing. |

### 3.3 Key Ground-Truth Rectangles (Top-Left Origin After Rotation, PDF Points `x0,y0,x1,y1`)

Complete coordinates for all 34 annotated natural marks and 10 region controls are frozen in `answer_key.json`. Representative critical marks and controls:

| Pair | Mark / Control ID | Type | Dir (`A→B`) | Left Rect (`x0,y0,x1,y1` pt) | Right Rect (`x0,y0,x1,y1` pt) | Opposite Empty Locator / Change & Reader Conclusion |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| `N1` | `A76BN_C01_rsp_plan_es6a` | Tiny callout | `added` | `234.00,182.16,242.64,185.76` | `234.00,182.16,242.64,185.76` | Blank upper arc inside Plan `ES-6A` circle; `"RSP"` added → use `RSP ES-6A`. |
| `N1` | `A76BN_C02_rsp_plan_es6d` | Tiny callout | `added` | `265.32,182.16,273.96,185.76` | `265.32,182.16,273.96,185.76` | Blank upper arc inside Plan `ES-6D` circle; `"RSP"` added → use `RSP ES-6D`. |
| `N1` | `A76BN_C03_rsp_elev_es6a` | Tiny callout | `added` | `360.00,298.80,369.00,302.40` | `360.00,298.80,369.00,302.40` | Blank upper arc inside Elevation `ES-6A` circle; `"RSP"` added → use `RSP ES-6A`. |
| `N1` | `A76BN_C04_rsp_elev_es6d` | Tiny callout | `added` | `391.32,298.80,400.32,302.40` | `391.32,298.80,400.32,302.40` | Blank upper arc inside Elevation `ES-6D` circle; `"RSP"` added → use `RSP ES-6D`. |
| `N1` | `A76BN_C05_rsp_elev_es7m` | Tiny callout | `added` | `317.52,354.96,333.36,363.24` | `317.52,354.96,333.36,363.24` | Upper arc of Elevation `ES-7M` circle; `"RSP"` added and `ES-7M` nudged down → use `RSP ES-7M`. |
| `N1` | `A76BN_C06_anchor_nuts_top` | Graphic detail | `added` | `289.44,313.92,301.68,320.40` | `289.44,313.92,301.68,320.40` | Pole baseplate anchor studs; drawn hex nuts/washers added (no text). |
| `N1` | `A76BN_C07_anchor_nuts_bottom` | Graphic detail | `added` | `289.44,344.88,301.68,350.28` | `289.44,344.88,301.68,350.28` | Lower anchorage plate; drawn hex nuts/washers added above/below plate (no text). |
| `N1` | `A76BN_C08_plot_date_corner` | Edge micro-stamp | `changed` | `763.20,550.80,776.88,552.96` | `763.20,550.80,776.88,552.96` | Corner plot date `7-1-24` → `11-12-24` (`2.2 pt` tall, `15.1 pt` from right edge). |
| `N1` | `A76BN_C09_left_edge_page62` | Edge mark | `removed` | `21.24,301.32,28.44,312.12` | `21.24,301.32,28.44,312.12` | Blank left outer margin on R; printed book page number `62` removed. |
| `N1` | `A76BN_C11_return_to_toc` | Edge mark | `removed` | `651.60,557.64,773.64,565.56` | `651.60,557.64,773.64,565.56` | Blank bottom-right margin on R; red `"Return to Table of Contents"` + `/Link` removed. |
| `N1` | `A76BN_R01_pe_seal` | Region control | `unchanged` | `714.00,92.00,764.00,136.00` | `714.00,92.00,764.00,136.00` | Pixel-identical (`0` diff px in both Poppler & MuPDF). |
| `N2` | `S34_C05_post_base_rsp_s35` | Callout text | `changed` | `329.76,519.84,493.56,532.44` | `329.76,519.84,493.56,532.44` | `Standard Plan S35` → `Revised Standard Plan RSP S35`. |
| `N2` | `S34_R01_pe_seal_replot` | Re-plot control | `unchanged` | `714.00,92.00,764.00,136.00` | `714.00,92.00,764.00,136.00` | Semantically identical P.E. seal C57793, lighter re-plot stroke weight (`1,909` diff px at 200 DPI MuPDF). |
| `N3` | `S31_C01_callout_s2_to_rsp_s109` | Shifted callout | `changed` | `549.72,180.72,575.28,199.08` | `540.00,165.24,566.28,183.60` | Circular callout shifted `(-9.7, -15.5) pt` and changed from `S2` → `RSP S109`. |
| `N4` | `S1_C01_canceled_stamp` | Flattened stamp | `added` | `38.00,125.00,725.00,520.00` | `38.00,125.00,725.00,520.00` | Diagonal outlined vector stamp `CANCELED BY ERRATA NO. 24-2 ON APRIL 21, 2025`. |
| `N5` | `W4p3_C01_header_year_4_to_5` | Tiny digit | `changed` | `82.80,38.52,86.40,43.92` | `82.80,38.52,86.40,43.92` | Header `Form W-4 (2024)` → `(2025)` (`3.6 × 5.4 pt`). |
| `N5` | `W4p3_C02_line1_year_4_to_5` | Tiny digit | `changed` | `185.03,449.26,189.71,456.10` | `185.03,449.26,189.71,456.10` | Step 4(b) Line 1 `2024` → `2025` (`4.7 × 6.8 pt`). |
| `N5` | `W4p3_C03_line2_deduction_amounts` | Numeric values | `changed` | `120.24,488.86,137.15,519.82` | `120.24,488.86,137.15,519.82` | `$29,200/$21,900/$14,600` → `$30,000/$22,500/$15,000`. |
| `N6` | `W4p4_C01_header_year_4_to_5` | Cap sentinel | `changed` | `82.80,38.52,86.40,43.92` | `82.80,38.52,86.40,43.92` | Header `4 → 5` alongside `>100` changed tax-table cells. |

### 3.4 Derived Controlled Diagnostics (Counted Separately From Natural Totals)

All derived PDFs preserve native vector text/blocks via `qpdf --qdf --stream-data=uncompress` + `q 1 0 0 1 tx ty cm ... Q` (for `/Rotate 270`: `tx = -dy_disp, ty = -dx_disp`; for `/Rotate 0`: `tx = dx_disp, ty = -dy_disp`), verified to `0 px` shift error at 200 DPI MuPDF, except `D2b/c/d` which test confirmed JPEG Q=55 4:2:0 recompression (`200 DPI` MuPDF render → optional integer pixel shift → minimal valid `792 × 612 pt` PDF with raw `/DCTDecode` stream).

- **`D1_A76BN_dx+4 / dx+8 / dx+8_dy+5 / dx+12`**: shifts of `caltrans_A76BN_2025_p20.pdf` (`4dfaa0d1b26a9f45`) against fixed `caltrans_A76BN_2024_p86.pdf` (`09c857c570f23626`).
- **`D1c_crop_*`**: border-cropped `A76BN` (`[16, 52, 780, 568] pt` → `764 × 516 pt` displayed) placing real edge marks `2.4–7.0 pt` from page edges (`62` at `x ∈ [5.2, 12.4]`, plot date at `x ∈ [747.2, 760.9]`, `Return to Table of Contents` at `y ∈ [505.6, 513.6]`, top copyright at `y ∈ [7.0, 17.5]`), shifted by `dx ∈ {0, -8, +6} pt` and `dy ∈ {+3, +6, +9, -8} pt`.
- **`D2a / D2b / D2c` (Zero-Change Nuisance Controls)**: `A76BN_2024` vs itself shifted `(+6, +4) pt` (`D2a`), JPEG Q=55 recompressed (`D2b`), or both shifted + JPEG Q=55 (`D2c`).
- **`D2d_rev_shift_jpg`**: `A76BN_2024` vs `A76BN_2025` shifted `(+6, +4) pt` + JPEG Q=55 (real revision + nuisance shift + ugly scan together).
- **`D3_w4_p3_shift`**: `irs_w4_2024_p3.pdf` (`0e987303083ecc88`) vs `irs_w4_2025_p3.pdf` (`65b9a6054b27df1a`) vector-shifted `(+6, +4) pt`.

---

## 4. Results on `6205377` vs `51e34a8` vs Alignment-Disabled Scratch

### 4.1 Genuine Publisher Revisions (`N1`–`N7`)

Every pair is counted once across directions (`FWD` + `REV` verified for each). **All three binaries (`51e34a8`, `scratch_noalign`, `6205377`) produced identical counts, regions, and `counts.picture` on all 7 natural pairs** because `detect_global_shift` did not trigger on any natural pair (including `N3_caltrans_S31`, where the ~10.4 pt vertical table shift is partial relative to the fixed outer frame and title block).

| Pair | Page Changed? | Alignment `(dx,dy) pt` | Changed px | Regions (`kept+omit`) | `counts.picture` | Expected Marks | Tightly Localized? | Correctly Identified (dir + blocks)? | Control FP | Key Finding |
| :--- | :---: | :--- | ---: | :--- | ---: | ---: | ---: | ---: | ---: | :--- |
| `N1_caltrans_A76BN` | Yes | `None` | 25,537 | `64+31` | 4 | 17 | **17 / 17** | **17 / 17** | **0 / 4** | 5/5 `"RSP"` bubbles, 2/2 hex-nut graphics, `2.2 pt` plot date, `62` all localized; exact `19↔13` role symmetry. |
| `N2_caltrans_S34` | Yes | `None` | 208,629 | `64+341` | 0 | 6 | **1 / 6** | **1 / 6** | **1 / 1** | Only `Return to TOC` localized (`91×8 pt`); re-plot border stroke weight chained 5 marks + P.E. seal into one `766.0 × 495.7 pt` whole-page box (`78,753 px`). |
| `N3_caltrans_S31` | Yes | `None` | 348,332 | `64+92` | 0 | 4 | **1 / 4** | **1 / 4** | **1 / 1** | Partial `(-0.36,-10.44) pt` shift failed 75% global gate; border chained `S2→RSP S109`, `485`, top `© 2025`, and P.E. seal into one `766.0 × 495.7 pt` whole-page box (`292,564 px`). |
| `N4_caltrans_S1` | Yes | `None` | 169,577 | `64+290` | 0 | 3 | **1 / 3** | **1 / 3** | **1 / 1** | Re-export anti-aliasing chained border + `463` + stamp into one `766.0 × 495.7 pt` box (`40,685 px`); unchanged instructions control emitted 6 FP regions (`48,542 px`). |
| `N5_irs_w4_p3` | Yes | `None` | 701 | `12+0` | 0 | 3 | **3 / 3** | **3 / 3** | **0 / 3** | Both tiny `4→5` digits (`4.3×5.6`, `5.6×7.4 pt`) and Line 2 amounts cleanly localized; 0 FP on all 3 controls. |
| `N6_irs_w4_p4` | Yes | `None` | 87,499 | `64+766` | 0 | 1 | **0 / 1** | **0 / 1** | — | **`MAX_REGIONS = 64` eviction:** `Form W-4 (2024→2025)` header (`46 px`) evicted into `766` omitted regions in both directions. |
| `N7_irs_w4_full_raw` | Yes (4/4 pp.) | `None` | pp. 1–4 | p3:`12+0`, p4:`64+766` | 1 | — | Matches `N5`/`N6` | Matches `N5`/`N6` | — | Raw untouched 4-page IRS PDFs match single-page extracts identically on pp. 3–4. |
| **Natural Totals (`N1`–`N6`)** | **6 / 6** | **0 aligned** | — | — | — | **34** | **23 / 34** | **23 / 34** | **3 / 10** | **11 non-localized marks:** 1 cap-evicted (`N6`), 10 buried inside whole-page `766×496 pt` re-plot border boxes (`N2`/`N3`/`N4`). **0 uncertain.** |

### 4.2 Derived Controlled Diagnostics (`D1`, `D1c`, `D2`, `D3`) — Kept Strictly Separate

Because `51e34a8` and `scratch_noalign` produced identical region outputs across all 15 derived pairs (`detect_global_shift` alone accounts for every difference between `51e34a8` and `6205377` on these sheets), they are grouped in the baseline column.

| Diagnostic Pair | Perturbation (vs Left) | `51e34a8` & `noalign` (`regs`, `px`) | `6205377` Alignment `(dx,dy) pt` | `6205377` (`regs`, `px`, `noise`) | `6205377` Expected Marks Localized | `6205377` Failure / Finding |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| `D1_A76BN_dx+4` | Vector shift `(+4, 0) pt` | `64+612`, `109,413` | **`None`** | `64+612`, `109,413`, `false` | Buried (`676` regs) | Pure horizontal shift rejected by 75% gate (`init=(+6,0)` found accurately!). |
| `D1_A76BN_dx+8` | Vector shift `(+8, 0) pt` | `64+518`, `114,373` | **`None`** | `64+518`, `114,373`, `false` | `14/17` (`C08,C09,C16` missed) | Pure horizontal shift rejected by 75% gate (`init=(+13,0)` cut L1 by 66%!). |
| `D1_A76BN_dx+8_dy+5` | Vector shift `(+8, +5) pt` | `64+272`, `164,128` | `(+8.04, +4.95)` | `64+47`, `16,555`, `false` | **`14/17`** (`0/4` ctrl FP) | **3 marks lost** (`C06` nuts, `C07` nuts, `C08` `2.2 pt` date); `right_bbox` off by `(-8.04,-4.95) pt`. |
| `D1_A76BN_dx+12` | Vector shift `(+12, 0) pt` | `64+457`, `117,767` | `None` | `64+457`, `117,767`, `false` | Buried (`521` regs) | Exceeds `MAX_SHIFT_PX = 16` (`12 pt = 19.4 px` at `EDGE=1280`). |
| `D1c_crop_dx0` | Tight crop `764×516`, `(0,0)` | `64+57`, `27,050` | `None` | `64+57`, `27,050`, `false` | `4/5` (`C08` evicted) | Baseline for edge sweep: `Return to TOC = 993 px`, `62 = 128 px`. |
| `D1c_crop_dy+3` | Tight crop, `(0, +3) pt` | — | `(0.00, +2.98)` | `64+…` | `TOC = 975 px` | Edge mark just touches bottom overlap bound `y1 = 513.0 pt`. |
| `D1c_crop_dy+6` | Tight crop, `(0, +6) pt` | `64+347`, `153,100` | `(0.00, +5.97)` | `64+50`, `16,798`, `false` | `TOC = 197 px` | **80% of `Return to TOC` silently clipped** outside `y1 = 510.0 pt`. |
| `D1c_crop_dy+9` | Tight crop, `(0, +9) pt` | `64+341`, `159,579` | `(0.00, +8.95)` | `64+…` | **`TOC = 0 px` (MISS)** | **100% of `Return to TOC` silently erased** in FWD & REV; zero unexamined-area report. |
| `D1c_crop_dx-8` | Tight crop, `(-8, 0) pt` | `64+411`, `117,048` | **`None`** | `64+411`, `117,048`, `false` | FWD `5/5`, REV `4/5` (`62` miss) | Pure horizontal shift rejected by 75% gate; asymmetric `62` miss in REV. |
| `D1c_crop_dx+6` | Tight crop, `(+6, 0) pt` | `64+543`, `113,849` | **`None`** | `64+543`, `113,849`, `false` | Buried (`607` regs) | Pure horizontal shift rejected by 75% gate. |
| `D1c_crop_dy-8` | Tight crop, `(0, -8) pt` | `64+251`, `157,764` | **`None`** | `64+251`, `157,764`, `false` | Buried (`315` regs) | Upward shift rejected by 75% gate. |
| `D2a_ctrl_shift` | **0-change ctrl:** `(+6, +4) pt` | `64+271`, `159,958` | `(+6.19, +3.71)` | `64+162`, `13,288`, `false` | **226 FP regs** | Fractional sub-pixel shift on thin CAD lines emits 226 FP regions (`noise=false`). |
| `D2b_ctrl_jpg55` | **0-change ctrl:** JPEG Q=55 | `64+42`, `197,085` | `None` | `64+42`, `197,085`, `false` | **106 FP regs** | JPEG Q=55 ringing exceeds `SUBSTANTIVE_PIXEL_DELTA = 52` on thin vector lines. |
| `D2c_ctrl_shift_jpg` | **0-change ctrl:** shift + Q=55 | `64+253`, `240,470` | **`None`** | `64+253`, `240,470`, `false` | **317 FP regs** | `init=(+10,+6)` found exact shift (71% L1 drop), rejected by 75% gate. |
| `D2d_rev_shift_jpg` | Real rev + shift + Q=55 | `64+295`, `250,431` | **`None`** | `64+295`, `250,431`, `false` | Buried (`359` regs, 4/4 ctrl FP) | `init=(+10,+6)` found exact shift (56% L1 drop), rejected by 75% gate. |
| `D3_w4_p3_shift` | IRS W-4 p. 3, `(+6, +4) pt` | `64+883`, `382,200` | `(+6.19, +4.33)` | `53+0`, `3,752`, `false` | `3/3` (fragmented, **42 FP regs**) | Header `4→5` shrank `46 → 3+4 px`; **`right_blocks=[]`** on `p1-e0`; wrong block `p1-e5` leaked into `right_blocks`; `right_bbox` off by `(-6.19,-4.33) pt`. |

---

## 5. Root-Cause Isolation (Answers to Section 03)

1. **Unexamined edge strips (`overlap_bounds`):** For `shift = (dx, dy)`, `segment_visual_regions_aligned` (`mod.rs:540-549`) inspects only `x ∈ [max(0,-dx) .. min(w, w-dx))` and `y ∈ [max(0,-dy) .. min(h, h-dy))`. The complementary strips on left and right are neither compared nor reported. On `D1c_crop_dy+9` (`dy = +8.95 pt`, bottom `8.95 pt` strip excluded on left), `"Return to Table of Contents"` (`y ∈ [505.6, 513.6]`) disappears from `993 px → 0 px` in both directions with no warning.
2. **Shifted 3×3 residual (`SHIFT_ENVELOPE_TOL = 48`) and `changed < 3`:** Measuring exact pixel counts on `D1_A76BN_dx+8_dy+5` at Librarian's `1280 × 989` raster (`dx = +13, dy = +8`):
   - `C01_rsp_plan_es6a` (in clear white space inside circle): `109` raw aligned diff px → `44` px with `env > 48` (survives above `33 px` cap).
   - `C06_anchor_nuts_top` (hugging black anchor-bolt lines): `204` raw aligned diff px → **`23` px** with `env > 48` → evicted below `33 px` 64th-region cutoff.
   - `C07_anchor_nuts_bottom`: `149` raw aligned diff px → `56` px split across two bolts (`~28 px` each) → both evicted below `33 px` cutoff.
   - `C08_plot_date_corner` (`7-1-24 → 11-12-24`, `2.2 pt` tall): `71` raw aligned diff px → **`6` px** with `env > 48` across 7 tiny digits (individual clusters hit `changed < 3` and cap eviction).
   - On `D3_w4_p3_shift` (`omit = 0`), `W4p3_C01` (`4→5`) shrank from `46 px` unshifted to two fragments of `4 px` and `3 px` (one pixel above `changed < 3`), while 42 horizontal-rule fractional-shift false positives (`0.6 pt` tall, up to `874 px` each) dominated the top of the region list because a 1-px line shifted by `+0.5 px` splits `[0, 255]` into `[128, 128]`, yielding `env_residual = 128 > 48` despite near-zero local ink-mass change.
3. **Right-page rectangle and block targeting after nonzero shift:** At `mod.rs:685-696` and `770-776`, `v.right_bbox` and `VisualRegion.bbox` use left-page pixel bounds `b`/`bb` without adding `(dx, dy)`, and `right_blocks` queries `right_map` with the unshifted left-page `rect`. On `D3_w4_p3_shift`, `p1-e0` (`Form W-4`) moved from `y ∈ [37.0, 45.6]` to `y ∈ [41.0, 49.6]`; the header change fragment at `y ∈ [38.4, 39.6]` hit `left_blocks = ['p1-e0']` but returned **`right_blocks = []`**, and a region at `y = 185.6` (`left_blocks = ['p1-fields']`) erroneously returned **`right_blocks = ['p1-e5', 'p1-fields']`**, sending the reviewer to the wrong paragraph on the right page.
4. **Why pure single-axis and JPEG-recompressed shifts fail alignment:** `detect_global_shift` (`mod.rs:407`) requires `aligned_exact * 4 <= zero_exact` (a rigid 75% reduction). On `D1_A76BN_dx+8` (`init = (+13, 0)` exact, 66% L1 drop), horizontal CAD lines still self-overlap at `(0, 0)`, keeping `zero_exact` artificially low so real revision edits exceed `25%` of `zero_exact`. On `D2c_ctrl_shift_jpg` (`init = (+10, +6)` exact, 71% L1 drop) and `D2d_rev_shift_jpg` (56% L1 drop), JPEG ringing across thin lines keeps `aligned_exact > 25%` of `zero_exact`.
5. **Whole-page border collapse on natural re-plots (`N2`, `N3`, `N4`):** When a publisher re-plots a framed CAD sheet with lighter stroke weight (confirmed on `S34`, `S31`, `S1`), the continuous outer rectangle (`[13, 58, 779, 554]`) chains through the `CELL = 4` BFS into one connected component whose bounding box (`766.0 × 495.7 pt`) spans every block on the sheet.

---

## 6. Scratch Remedy Evaluation (Tested Outside Repo Only)

In an isolated scratch clone of `6205377` (`librarian_remedy`, never committed), we tested four targeted edits to `crates/librarian-native/src/studio/comparison/mod.rs`:
1. Shift `v.right_bbox`, add `VisualRegion.right_bbox: Option<Rect>` when shifted, and query `right_blocks` with shifted `right_rect`.
2. Report `unexamined_left_strips`, `unexamined_right_strips`, `unexamined_left_ink_pixels`, and `unexamined_right_ink_pixels` on `VisualAlignment` whenever `applied_shift != (0, 0)`.
3. Relax `detect_global_shift` acceptance from `4×` to `3×` envelope drop OR (`2×` envelope drop AND `2×` L1 drop), and set `rendering_noise_only = !substantive`.
4. Test changing the shifted pixel filter from `res > 48` to `res > 32 && signed_3x3_diff_sum >= 72` (hoping to kill conserved-mass horizontal-rule false positives while recovering tiny marks).

### Measured Impact Across Same Pairs, Controls, and Untouched Pairs

| Case Category | Pair | `6205377` (Before) | `scratch_remedy` (After) | Verdict |
| :--- | :--- | :--- | :--- | :--- |
| **Untouched natural pairs** | `N1`–`N7` (all 7 pairs) | Identical baseline | **100% identical** (`0` false alignment triggers, `0` region changes) | **No regression** |
| **Right-page targeting** | `D3_w4_p3_shift` (`C01` header `4→5`) | `4+3 px`, `right_blocks=[]`, `rb-lb=(0,0)` | **Single `9 px` region**, `right_blocks=['p1-e0']`, `right_bbox=[89.1,42.7,2.5×4.9]`, `rb-lb=(+6.19,+4.33)` | **Fixed** |
| **Right-page targeting** | `D1_A76BN_dx+8_dy+5` | `rb-lb = (0.0, 0.0)` | **`rb-lb = (+8.04, +4.95) pt`**; `VisualRegion.right_bbox` emitted | **Fixed** |
| **Unexamined edge strips** | `D1c_crop_dy+9` (`TOC` clipped 100%) | Silent `0 px` miss, no warning | **`unexamined_left_ink_pixels = 1,253` (FWD) / `right = 1,253` (REV)** with exact `[0, 507.0, 764, 516]` strip | **Fixed (symmetric)** |
| **Unexamined edge strips** | `D1c_crop_dx-8` (`62` clipped) | `align=None`, `475` regs | **`align=(-7.76, 0)`**, `154` regs, **`unexamined_left_ink_pixels = 91` (FWD) / `right = 91` (REV)** | **Fixed (symmetric)** |
| **Pure horizontal shift** | `D1_A76BN_dx+8` | `align=None`, `582` regs, `114,373 px`, missed `62` & right title | **`align=(+8.04, 0)`**, `113` regs, `17,873 px` (`-84%`), recovers `62` & right title | **Fixed** |
| **Shift + ugly scan ctrl** | `D2c_ctrl_shift_jpg` | `align=None`, `317` regs, `240,470 px` | **`align=(+6.19,+3.71)`**, `112` regs, `31,823 px` (`-87%`) | **Improved (still 112 FP)** |
| **Control got WORSE** | `D2a_ctrl_shift` | `13,288 px`, **`226` regs (`64+162`)** | `3,282 px` (`-75%`), **but `261` regs (`64+197`)** | **Region count worse** |
| **Control got WORSE** | `D3_w4_p3_shift` | `3,752 px`, **`53` regs (`53+0`)** | `2,310 px` (`-38%`), **but `319` regs (`64+255`)** | **Region count worse** |
| **Still unresolved** | `D1_A76BN_dx+8_dy+5` (`C06,C07,C08`) & `D2d_rev_shift_jpg` | `14/17` (`C06,C07,C08` missed); `D2d` `align=None` | Still `14/17` (`C06,C07,C08` missed); `D2d` still `align=None` | **Unresolved** |

**Recommendation for Root:** Changes (1) shifted `right_bbox`/`right_blocks`, (2) explicit `unexamined_*_strips` + ink counts, and (3) relaxed alignment acceptance gate (`3×` env OR `2×` env + `2×` L1) are strictly positive across every natural and diagnostic pair with zero regressions. Change (4) — lowering `SHIFT_ENVELOPE_TOL` from `48` to `32` with `mean3 >= 72` — **should not be adopted**, because while it cut false pixels by 38%–75%, it fragmented sub-pixel glyph edges into far more tiny clusters (`D3`: `53 → 319` regions; `D2a`: `226 → 261` regions). Handling fractional-shift thin lines cleanly requires sub-pixel bilinear resampling (or a 2×2 bilinear interpolation residual) rather than a lower 3×3 envelope threshold, and recovering small marks on busy sheets requires addressing both `MAX_REGIONS = 64` prioritization and closed border-frame chaining.

---

## 7. Execution Provenance, Binaries, Engines, and Error Log

- **OS & Independent Tools:** Linux x86_64 (Ubuntu 24.04); `pdftoppm 24.02.0`; `mutool 1.23.10`; `qpdf 11.9.0`.
- **Pinned Rendering Engine:** `PDFium 8066` (`libpdfium.so` SHA-256: `7670b3c597b02dfa3f98b23b49c3bb52536312f1ea686b739321731b6011f5a9`; archive SHA-256: `0b43f405477cf2cfc4dbff06905093c3309756c6bca1fb9da99234a2ca97fed2`).
- **Binaries Evaluated (all `librarian-cli 0.1.0`, fresh project directories per binary):**
  - `head_6205377` (`6205377c2055ba44e144cb6ef17103149f56a18b`): `426eb9c20011012eb6b6a41701c04d8bd79702e79f3437c29395d478d8f1f0e9`
  - `hist_51e34a8` (`51e34a82a2454c6562d92938b06880a8cf405748`, `CARGO_PROFILE_RELEASE_LTO=off`): `4822187afa12d8e0b47eb737f719a8fff7ee4c7254c086be262bc17e5977cdf0`
  - `scratch_noalign` (`6205377` with `detect_global_shift` bypassed): `03d80a72f27a708a21df11f5a41bbd76f86386decca037218d15cc62f46de61b`
  - `scratch_remedy` (`6205377` + Section 6 scratch edits): `f68d6c4a4620488d034e9236c497eac56c467346f095b0fd0137aa619f81ff67`
- **Invocation Flags:** `librarian --library <lib> rip <pdf> -o <fresh-proj> --json` and `librarian --library <lib> --json studio compare <proj-A> <proj-B>` (plus reverse `<proj-B> <proj-A>`).
- **Failed Imports or Comparisons:** `0` across `119` `rip` runs (including raw 80-page AES-256 locked `caltrans_2025_revised.pdf` and raw 4-page IRS Form W-4 PDFs) and `176` directional `studio compare` runs across all four binaries.
