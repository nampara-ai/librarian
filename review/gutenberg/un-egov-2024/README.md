# Independent Source Examination: UN E-Government Survey 2024 (PDF Pages 102–103)

## 1. Provenance, Sources, Digests, and Page Correspondence

| Field | Value |
| :--- | :--- |
| Audit branch | `gutenberg/un-egov-chart-audit-20261228` |
| Exact `origin/main` base revision | `3dd35f6621cbb13ca74b37a3f2d6445309885e4c` |
| Machine-readable companions | [`observations.csv`](observations.csv) (260 panel-category-series slots; 114 explicitly printed observations), [`elements.csv`](elements.csv) (144 structural, textual, legend, axis, non-chart, and clipped-invisible elements) |
| Independence & prior exposure | Zero prior exposure to these pages. No Librarian engine, `librarian-raster-charts`, `librarian-charts`, third-party chart parser, benchmark answer file, evaluation label, or held-out material was executed or inspected. Only the official UN Web PDF and the two authorized ParseBench-2 single-page inputs were examined. |

### Source Inputs Examined

| Label | Filename | Public Source URL | Bytes | SHA-256 |
| :--- | :--- | :--- | ---: | :--- |
| UN Original (Web version) | `(Web version) E-Government Survey 2024 1392024.pdf` | `https://desapublications.un.org/sites/default/files/publications/2024-09/%28Web%20version%29%20E-Government%20Survey%202024%201392024.pdf` | 5,322,312 | `a5f3a97fc0a440760d7b95ff788a9021591590192d1965e43b6ce62d171881b` |
| ParseBench-2 p102 | `charts/(Web_version)_E-Government_Survey_2024_1392024_p102.pdf` | `https://huggingface.co/datasets/llamaindex/ParseBench-2/resolve/main/charts/%28Web_version%29_E-Government_Survey_2024_1392024_p102.pdf` | 221,966 | `a38012ab30e61b404cfd4aa7c3d2f7749e9ddf437ff9669469b278787698d395` |
| ParseBench-2 p103 | `charts/(Web_version)_E-Government_Survey_2024_1392024_p103.pdf` | `https://huggingface.co/datasets/llamaindex/ParseBench-2/resolve/main/charts/%28Web_version%29_E-Government_Survey_2024_1392024_p103.pdf` | 166,467 | `255074aa91abf70fd9b1c84d3e017407f144bee78e321c2b97254a0388a13888e` |

### Source Equivalence and Structural Differences

Both ParseBench-2 PDFs represent the exact same printed pages as physical PDF pages 102 and 103 of the published UN DESA Web version:

- **Pixel identity at 300 DPI (`2550 × 3300` RGB)**: Rendering via `pdftoppm -png -r 300` yields **zero pixel differences** (`max_abs_diff = 0`, `nonzero_pixels = 0`) and identical PNG SHA-256 digests:
  - PDF page 102 (`pb_p102-1.png` == `un_page-102.png`): `5eb13531a1999519b0e319fc9433ba8432baa01532ec6d573e7049ad16d6acaf`
  - PDF page 103 (`pb_p103-1.png` == `un_page-103.png`): `7c6160865bab1f0f25d1d7a7549a9a824c2096f9af4e1405aded56758169e454`
- **Page geometry**: Identical on all inputs — `612.00 × 792.00 pt` (US Letter), rotation `0°`, with `MediaBox = CropBox = BleedBox = TrimBox = ArtBox = [0.00, 0.00, 612.00, 792.00]`.
- **Content type**: Pure vector PDFs (`pdfimages -list` reports 0 embedded raster images on both pages).
- **Text bounding-box identity**: `pdftotext -bbox-layout` produces byte-identical `<doc>` bodies between ParseBench-2 and the UN Original; the only diff is the `<meta>` header block (`Creator: Adobe InDesign CS6 (Macintosh)`, `Producer: Adobe PDF Library 10.0.1`, `CreationDate/ModDate: 2024-09-13 UTC`).
- **Container differences only**: UN Original is a 205-page PDF 1.6 file with an XMP metadata stream and AcroForm dictionary; the ParseBench-2 extracts are 1-page PDF 1.7 splits with document-level metadata and AcroForm stripped, and renumbered internal PDF object IDs (identical font list and drawing streams).

### Page-Number Correspondence

In `(Web version) E-Government Survey 2024 1392024.pdf` (205 physical pages total):

- Physical PDF page `1`: unnumbered cover.
- Physical PDF page `2`: title page (implied `i`).
- Physical PDF pages `3–25`: Roman-numbered front matter (`ii`–`xxiv`, 25 front-matter pages total).
- Physical PDF page `26`: printed Arabic page `1` (Chapter 1 start).
- Exact relationship: `physical_pdf_page = printed_page + 25`.

| Development Filename | Physical PDF Page | Printed Page Number | Printed Figures on Page |
| :--- | :---: | :---: | :--- |
| `(Web_version)_E-Government_Survey_2024_1392024_p102.pdf` | 102 | 77 | Figure 2.34, Figure 2.35 |
| `(Web_version)_E-Government_Survey_2024_1392024_p103.pdf` | 103 | 78 | Figure 2.36 |

---

## 2. Inspection Commands and Coordinate Convention

### Rendering and Inspection Commands

All downloaded PDFs, renders, and zoomed crops were stored outside the Git repository in an isolated scratch directory (`$SCRATCH`).

```bash
# Geometry, embedded image, and font inspection
pdfinfo -box "$IN/parsebench_..._p102.pdf"
pdfinfo -f 101 -l 104 -box "$IN/un_egov_survey_2024_web_1392024.pdf"
pdfimages -list "$IN/parsebench_..._p102.pdf"
pdffonts "$IN/parsebench_..._p102.pdf"

# 300 DPI full-page equivalence renders and 600 DPI magnification renders (5100 x 6600 px)
pdftoppm -png -r 300 "$IN/parsebench_..._p102.pdf" "$REND/pb_p102"
pdftoppm -png -r 300 -f 101 -l 104 "$IN/un_egov_survey_2024_web_1392024.pdf" "$REND/un_page"
pdftoppm -png -r 600 "$IN/parsebench_..._p102.pdf" "$REND/pb_p102_600"
pdftoppm -png -r 600 "$IN/parsebench_..._p103.pdf" "$REND/pb_p103_600"

# Word/line bounding boxes in PDF points
pdftotext -bbox-layout "$IN/parsebench_..._p102.pdf" "$SCRATCH/pb_p102_bbox.html"
pdftotext -bbox-layout "$IN/parsebench_..._p103.pdf" "$SCRATCH/pb_p103_bbox.html"
```

Visual inspection was performed directly on both 300-DPI full-page renders, 600-DPI chart crops, magnified crops of the narrow/overlapping lower rows of Figures 2.35 and 2.36, and visual bounding-box verification overlays drawn onto the 600-DPI renders. PDF vector paths, Form XObjects (`/Fm0..Fm50`), clipping paths (`W`/`W*`), and extended graphics state opacities (`/ExtGState` `/ca`) were inspected directly via `pypdf.generic.ContentStream` alongside sRGB median pixel sampling from the 600-DPI renders.

### Coordinate Convention

- **Units**: PDF user-space points (`1 pt = 1/72 inch`).
- **Page size**: `612.00 × 792.00 pt`, rotation `0°`.
- **Origin**: **Top-left origin** `(x0, y0, x1, y1)` with `x` increasing rightward (`0..612`) and `y` increasing downward (`0..792`). This matches `pdftotext -bbox-layout` directly and maps linearly to raster pixels via `px = pt × DPI / 72`.
- **Conversion to native PDF bottom-left origin**: `x0_pdf = x0`, `x1_pdf = x1`, `y0_pdf = 792.00 - y1`, `y1_pdf = 792.00 - y0`.
- **Dual rectangles in `observations.csv`**: Every printed observation records both `label_{x0,y0,x1,y1}_pt` (the text bounding box) and `mark_{x0,y0,x1,y1}_pt` (the associated vector bar rectangle), because 37 of 114 printed labels extend past their bar's right edge.

---

## 3. Complete Printed Transcription

**Non-estimation rule**: Every value in the tables below is an explicitly printed string. Unlabeled `No` bars and unprinted `Yes` / `Machine-readable` slots are never estimated from bar widths. Notation in summary tables:

- `— (no bar)` = no graphical mark drawn for that series in that cell and no printed value (e.g., `LDC/SIDS` rows rendered as a 100% light-gray `No` bar with no colored `Yes` bar and no printed `0%`).
- `unlabeled` = graphical bar rectangle is drawn, with no printed number (all 104 `No` bar segments across the three figures).

### Shared Visual Structure Across All Three Figures

All three figures are **five-panel horizontal 100%-stacked bar small-multiples** sharing one right-aligned category-label column on the left and five country-grouping columns (`SIDS`, `LDCs`, `LLDCs`, `LDC/LLDCs`, `LDC/SIDS`) across the horizontal span:

- **Axes, ticks, units, and scale**:
  - **Vertical category axis**: Present on the **left edge of Panel 1 (`SIDS`) only** — a thin black vertical line (`0.47–0.50 pt`) with short left-pointing horizontal category-boundary tick marks separating rows (`5` ticks in Fig 2.34, `11` in Fig 2.35, `9` in Fig 2.36). Panels 2–5 have no vertical spine or ticks.
  - **Horizontal value axis**: **Absent** on all three figures. There is no X-axis line, no numeric tick label (`0%`, `50%`, `100%`), no gridline, no axis title, and no multiplier. The unit (`%`) is conveyed by `"Percentage of countries..."` in each figure title and the trailing `%` suffix on every printed observation. Full panel track width represents 100% (subject to the right-edge truncation defect on Panel 5 of Figure 2.35 documented in Section 4).

### Legend Color Table (Identical Hue Palette Across Figures 2.34, 2.35, and 2.36)

| Panel | Country Group | `Yes` Rendered Hex (PDF RGB, `ca=1.00`) | `Machine-readable` (Fig 2.36 only) Rendered Hex (PDF RGB, `ca`) | `No` Rendered Hex (PDF RGB, `ca=1.00`) |
| :---: | :--- | :--- | :--- | :--- |
| 1 | `SIDS` | `#32589b` (`0.197, 0.346, 0.609`) | `#c1cde1` (`0.197, 0.346, 0.609`, `/GS3 ca=0.30`) | `#dcddde` (`0.862, 0.866, 0.871`) |
| 2 | `LDCs` | `#d19f2a` (`0.820, 0.623, 0.166`) | `#f1e2bf` bar / `#f2e3c1` swatch (`0.820, 0.623, 0.166`, `/GS3 ca=0.30` bar, `/GS4 ca=0.29` swatch) | `#dcddde` (`0.862, 0.866, 0.871`) |
| 3 | `LLDCs` | `#104a64` (`0.064, 0.291, 0.393`) | `#b7c8d0` (`0.064, 0.291, 0.393`, `/GS3 ca=0.30`) | `#dcddde` (`0.862, 0.866, 0.871`) |
| 4 | `LDC/LLDCs` | `#ffc20e` (`0.999, 0.760, 0.054`) | `#ffedb6` (`0.999, 0.760, 0.054`, `/GS3 ca=0.30`) | `#dcddde` (`0.862, 0.866, 0.871`) |
| 5 | `LDC/SIDS` | `#0087b7` (`0.000, 0.529, 0.716`) | `#b2dbe9` (`0.000, 0.529, 0.716`, `/GS3 ca=0.30`) | `#dcddde` (`0.862, 0.866, 0.871`) |

---

### Figure 2.34 (PDF Page 102 / Printed Page 77)

- **Printed Title**: `Figure 2.34 Percentage of countries in special situations that have implemented organizational features of the OSI institutional framework subindex, 2024` `[68.03, 63.44, 544.27, 87.69]`
- **Printed Internal Subtitle**: `Organizational aspects of the institutional framework` `[75.83, 117.72, 276.77, 127.20]`
- **Enclosing Frame**: `[68.03, 106.41, 544.00, 278.70]` (`0.5 pt` black)
- **Legend Entries**: Per-panel `Yes` (colored swatch) and `No` (`#dcddde` swatch). All five `Yes` legend words are printed in `#32589b` blue (`FrutigerLTStd-Light 6.30 pt`); `No` is near-black (`#010101`).
- **Source Note**: `Source: 2024 United Nations E-Government Surveys.` `[67.32, 286.29, 224.58, 294.46]` (note plural `Surveys.`).
- **Printed Observations** (20 printed `Yes` values; 0 printed `No` values; 14 unlabeled `No` bars; 6 cells at `100%` have no `No` bar drawn):

| # | Category (Printed Wording) | `SIDS` (`Yes` / `No`) | `LDCs` (`Yes` / `No`) | `LLDCs` (`Yes` / `No`) | `LDC/LLDCs` (`Yes` / `No`) | `LDC/SIDS` (`Yes` / `No`) |
| :---: | :--- | :---: | :---: | :---: | :---: | :---: |
| 1 | Availability of names/titles of heads of government agencies/departments/ministries | `97%` / unlabeled | `84%` / unlabeled | `84%` / unlabeled | `88%` / unlabeled | `100%` / — (no bar) |
| 2 | Information on national portal about a national Chief Information Officer (CIO) or equivalent | `68%` / unlabeled | `67%` / unlabeled | `75%` / unlabeled | `69%` / unlabeled | `50%` / unlabeled |
| 3 | Availability of organizational structure and/or chart of the government | `97%` / unlabeled | `89%` / unlabeled | `94%` / unlabeled | `88%` / unlabeled | `100%` / — (no bar) |
| 4 | Links on the national portal to any subnational/local government agencies | `97%` / unlabeled | `100%` / — (no bar) | `100%` / — (no bar) | `100%` / — (no bar) | `100%` / — (no bar) |

---

### Figure 2.35 (PDF Page 102 / Printed Page 77)

- **Printed Title**: `Figure 2.35 Percentage of countries in special situations with legislative frameworks relevant to e-government development, 2024` `[68.24, 377.12, 544.47, 401.37]`
- **Printed Internal Subtitle**: `Availability of legislation, policy or strategy documents on:` `[74.62, 431.48, 293.58, 440.96]`
- **Enclosing Frame**: `[68.24, 420.91, 543.76, 590.28]` (`0.5 pt` black)
- **Legend Entries**: Per-panel `Yes` (colored swatch) and `No` (`#dcddde` swatch), all legend text in black (`FrutigerLTStd-Light 6.40 pt`).
- **Source Note**: `Source: 2024 United Nations E-Government Surveys.` `[67.53, 597.87, 224.79, 606.03]` (plural `Surveys.`).
- **Printed Observations** (48 printed `Yes` values; 0 printed `No` values; 50 unlabeled `No` bars; **2 `LDC/SIDS` slots have no `Yes` bar and no printed value** — full-track gray `No` bar only, NOT a printed `0%`):

| # | Category (Printed Wording, Verbatim) | `SIDS` (`Yes` / `No`) | `LDCs` (`Yes` / `No`) | `LLDCs` (`Yes` / `No`) | `LDC/LLDCs` (`Yes` / `No`) | `LDC/SIDS` (`Yes` / `No`) |
| :---: | :--- | :---: | :---: | :---: | :---: | :---: |
| 1 | Digital ID | `54%` / unlabeled | `51%` / unlabeled | `72%` / unlabeled | `56%` / unlabeled | `13%`\* / unlabeled |
| 2 | Data privacy and data protection | `62%` / unlabeled | `60%` / unlabeled | `88%` / unlabeled | `75%` / unlabeled | `38%` / unlabeled |
| 3 | Cybersecurity | `65%` / unlabeled | `64%` / unlabeled | `91%` / unlabeled | `81%` / unlabeled | `38%` / unlabeled |
| 4 | E-government or digital government | `65%` / unlabeled | `62%` / unlabeled | `78%` / unlabeled | `69%` / unlabeled | `63%` / unlabeled |
| 5 | Freedom of or access to information act | `54%` / unlabeled | `53%` / unlabeled | `78%` / unlabeled | `75%` / unlabeled | `25%`\* / unlabeled |
| 6 | Open government data | `22%`\*† / unlabeled | `33%` / unlabeled | `56%` / unlabeled | `38%` / unlabeled | **— (no bar)** / unlabeled |
| 7 | E-participation | `27%` / unlabeled | `20%`\* / unlabeled | `34%` / unlabeled | `19%`\* / unlabeled | `13%`\* / unlabeled |
| 8 | `Misinformaiton,` disinformation or fake news‡ | `19%`\*† / unlabeled | `18%`\* / unlabeled | `34%` / unlabeled | `19%`\* / unlabeled | **— (no bar)** / unlabeled |
| 9 | Cloud | `32%` / unlabeled | `13%`\* / unlabeled | `25%`\*† / unlabeled | `13%`\* / unlabeled | `13%`\* / unlabeled |
| 10 | AI | `19%`\*† / unlabeled | `11%`\* / unlabeled | `22%`\*† / unlabeled | `6%`\* / unlabeled | `25%`\* / unlabeled |

\* Label bounding box extends past the right edge of its `Yes` bar onto the adjacent gray `No` bar.
† White text (`#ffffff`) overhanging onto `#dcddde` light gray (low contrast on trailing `%`).
‡ Printed verbatim with the transposition typo **`Misinformaiton,`** (body prose immediately above Figure 2.35 spells `misinformation` correctly).

---

### Figure 2.36 (PDF Page 103 / Printed Page 78)

- **Printed Title**: `Figure 2.36 Percentage of countries in special situations with OGD portals and various aspects of open data governance` `[67.75, 365.90, 543.95, 390.15]` (no year in title).
- **Printed Internal Subtitle**: None.
- **Enclosing Frame**: `[67.75, 409.60, 543.97, 566.81]` (`0.5 pt` black).
- **Legend Entries**: Three items per panel — `Yes` (`FrutigerLTStd-Light 5.08 pt`, opaque color swatch), `Machine-readable` (`Times-Roman 5.08 pt`, 30%/29%-opacity tinted swatch via `/GS3`/`/GS4`), and `No` (`Times-Roman 5.08 pt`, `#dcddde` swatch).
- **Source Note**: `Source: 2024 United Nations E-Government Survey.` `[141.80, 573.98, 295.70, 582.15]` (singular `Survey.`).
- **Explanatory Note**: `Note: The availability of OGD in machine-readable formats is indicated by the lighter shades of the same colours in the regional performance graphs.` `[141.80, 585.22, 543.57, 601.78]`
- **Footnote**: `* The availability of OGD in real time for both machine-readable and non-machine-readable data sets.` `[141.80, 604.89, 445.56, 613.02]` (orphaned `*`: no `*` appears inside Figure 2.36's plot area).
- **Printed Observations** (46 printed values total = **36 `Yes`** + **10 `Machine-readable`**; 0 printed `No` values; 40 unlabeled `No` bars; 4 absent `Yes` bars in `LDC/SIDS` rows 4, 5, 6, 8; 30 absent `Machine-readable` slots in rows 1–5 & 8 where bars are not split by machine-readability):

| # | Category (Printed Wording) | `SIDS` (`Yes` \| `Mach-read` \| `No`) | `LDCs` (`Yes` \| `Mach-read` \| `No`) | `LLDCs` (`Yes` \| `Mach-read` \| `No`) | `LDC/LLDCs` (`Yes` \| `Mach-read` \| `No`) | `LDC/SIDS` (`Yes` \| `Mach-read` \| `No`) |
| :---: | :--- | :---: | :---: | :---: | :---: | :---: |
| 1 | There is an OGD portal | `73%` \| — \| unl. | `67%` \| — \| unl. | `81%` \| — \| unl. | `75%` \| — \| unl. | `63%` \| — \| unl. |
| 2 | National portals provide GIS or other geospatial data | `68%` \| — \| unl. | `51%` \| — \| unl. | `53%` \| — \| unl. | `50%` \| — \| unl. | `63%` \| — \| unl. |
| 3 | Public can request or propose new OGD data sets | `35%` \| — \| unl. | `31%` \| — \| unl. | `34%` \| — \| unl. | `25%` \| — \| unl. | `38%` \| — \| unl. |
| 4 | There is open data licensing for OGD | `24%` \| — \| unl. | `18%`\* \| — \| unl. | `31%` \| — \| unl. | `25%` \| — \| unl. | **— (no bar)** \| — \| unl. |
| 5 | Information is available about competitions, hackathons, or events around the use of OGD | `11%`\*† \| — \| unl. | `11%`\* \| — \| unl. | `31%` \| — \| unl. | `25%` \| — \| unl. | **— (no bar)** \| — \| unl. |
| 6 | OGD is available in real time | `14%`\*†§ \| `5%`\*§ \| unl. | `16%`\*§ \| `11%`\*§ \| unl. | `19%`\*†§ \| `6%`\*§ \| unl. | `19%`\*§ \| `6%`\*§ \| unl. | **— (no bar)** \| **`13%`\*¶** \| unl. |
| 7 | There are OGD available on national government expenditures or budget | `68%` \| `19%`\* \| unl. | `62%` \| `18%`\* \| unl. | `47%` \| `41%` \| unl. | `63%` \| `19%`‡ \| unl. | `38%` \| `25%`\* \| unl. |
| 8 | There are participatory budgeting mechanisms on national portals | `11%`\*† \| — \| unl. | `13%`\* \| — \| unl. | `16%`\*† \| — \| unl. | `13%`\* \| — \| unl. | **— (no bar)** \| — \| unl. |

\* Label overhangs its bar segment's right edge.
† White text (`#ffffff`) overhanging onto `#dcddde` gray or light-tinted adjacent bar (most severe on `SIDS` rows 5 and 8 `11%`, where the second `1` and `%` sit wholly on `#dcddde`).
§ Adjacent PDF text bounding boxes overlap in the same cell: `14%`/`5%` (`0.61 pt` overlap; `14%` shrunk to `5.53 pt`), `16%`/`11%` (`0.77 pt` overlap), `19%`/`6%` (`0.42 pt` overlap), `19%`/`6%` (`0.66 pt` overlap). All four `Machine-readable` labels (`5%`, `11%`, `6%`, `6%`) sit predominantly over the gray `No` bar.
¶ **Critical attribution evidence**: In `LDC/SIDS` row 6 (`OGD is available in real time`), the leftmost bar (`[476.69, 512.08, 484.44, 524.30]`) is **light cyan `#b2dbe9`** (Form XObject `/Fm41` under `/GS3 ca=0.30`, identical to the `Machine-readable` legend swatch `/Fm46` and row 7 `25%` bar) and its `13%` label is set in **black** (`#000000`, matching all 9 other `Machine-readable` labels, whereas all four `LDC/SIDS` `Yes` labels in Fig 2.36 are `#ffffff` white). No dark-cyan `Yes` bar is present.
‡ `19%` on `LDC/LLDCs` row 7 is set at `4.23 pt` (vs `5.92 pt` on all other row 7 labels) so it fits inside the `11.24 pt`-wide pale-yellow bar.

---

## 4. Ambiguities, Unresolved Semantics, and Four High-Impact Extraction Traps

### 4.1 Semantic & Editorial Ambiguities Preserved Without Resolving by Guess

1. **Zero vs absent in all-gray `LDC/SIDS` rows (5 cells across Fig 2.35 & Fig 2.36, plus `Yes` in Fig 2.36 row 6)**: Visually and in the PDF vector stream, these slots contain a full-width `#dcddde` `No` bar (`100%` of panel track) with **no colored `Yes` bar and no printed `"0%"`**. While a domain reader may reasonably infer `0%` from the 100%-stacked visual encoding, the document does not explicitly print `"0%"`. Both `observations.csv` and the tables above preserve `printed_text = ""` and `observation_status = "absent_mark_in_100pct_stack"`.
2. **Meaning of `Yes` vs `Machine-readable` in Figure 2.36 rows 6–7**: Geometrically, `Yes` (dark shade), `Machine-readable` (light shade), and `No` (gray) are drawn as **disjoint stacked segments** summing to 100% of each panel track (e.g., `SIDS` row 7: `68% + 19% = 87%`, gray remainder `13.4%`). However, the legend titles (`Yes` / `Machine-readable` / `No`), the `Note:` (`"indicated by the lighter shades of the same colours in the regional performance graphs"`), and the orphaned `*` note (`"for both machine-readable and non-machine-readable data sets"`) leave two defensible readings of the dark `Yes` bar on rows 6–7: (a) countries providing OGD *only in non-machine-readable format* (disjoint from the lighter `Machine-readable` bar), or (b) countries providing OGD in machine-readable format vs non-machine-readable format with the note wording inverted. Checking the Survey's Technical Appendix microdata (out of scope for this independent page audit) would settle which subset corresponds to the dark vs light bar; transcription preserves the exact printed legend names (`Yes`, `Machine-readable`, `No`) verbatim.
3. **Orphaned `*` footnote in Figure 2.36**: The `*` marker appears only at the start of the bottom footnote (`[141.80, 604.89, 445.56, 613.02]`) and nowhere inside the chart frame. Its association with row 6 (`OGD is available in real time`) is semantic, not typographical.
4. **`Note:` wording mismatch**: Figure 2.36's `Note:` references `"the regional performance graphs"`, although Figure 2.36 displays country groupings in special situations (`SIDS..LDC/SIDS`), not geographic regions.

### 4.2 Four Concrete PDF & Geometric Traps (Reproducible for Root)

1. **Trap 1 — Clipped Invisible Illustrator Artboard Ghost Text (265 runs on p102, 192 runs on p103)**:
   - Each chart was placed in Adobe InDesign CS6 from a larger multi-chart Illustrator artboard and masked by a PDF clipping rectangle (`W n`, e.g., `[103.47, 106.41, 544.00, 278.70]` for Figure 2.34 and `[74.68, 409.60, 543.97, 566.81]` for Figure 2.36).
   - **Zero pixels are rendered outside the clip boxes**, yet `pdftotext` and any PDF parser that ignores `W`/`W*` clipping paths extracts phantom text directly colliding with real content:
     - **Page 102, `y = 64.19..76.90`**: Clipped `"Yes No Metrix..."` intersects Figure 2.34's title line.
     - **Page 102, `y = 332.78..351.72`**: Clipped `"193 UN Member States"` interleaves into the body paragraph (`"...and 193 / 1 out UN / 10 Member / States LDCs."`).
     - **Page 102, `y = 354.78..465.21`**: Clipped `"Africa..Oceania"` and `"Very high..Low EGDI"` intersect Figure 2.35's title, while clipped panel headers **`"SIDS"`** (`x=420.3..437.3`) and **`"LDCs"`** (`x=499.9..521.4`) land **directly on top of Figure 2.35's real Panel 4 (`LDC/LLDCs`) and Panel 5 (`LDC/SIDS`) headers**, and clipped `"Yes No Metrix"` cuts across Figure 2.35 row 3 (`y = 496.0`)!
     - **Page 103, `y = 336.19..344.17`**: Four clipped `"Yes Machine-readable No"` legend rows plus 4 clipped swatches (`/Fm47..Fm50`) sit directly above Figure 2.36 beside `"(see figure 2.36)."`.
     - **Page 103, `y = 616.87..800.12`**: Clipped `"193 UN Member States"`, `"Africa..Oceania"`, `"Very high..Low EGDI"`, `"SIDS..LDC/SIDS"`, `"EDGI 2024 levels"` (with typo `EDGI`), and `"Yes No Metrix"` fill the blank bottom margin.
   - **Deterministic defense**: Clip every text glyph and vector path against the active cumulative PDF clipping rectangle (`W`/`W*` + Form XObject `/BBox`) before layout or chart extraction.

2. **Trap 2 — Alpha-Only Series Encoding (`ExtGState` `/ca` Transparency)**:
   - On page 103, all 10 `Machine-readable` bars (`/Fm37..Fm41`) and all 5 `Machine-readable` legend swatches (`/Fm42..Fm46`) declare the **exact same base fill RGB (`scn`)** as their panel's `Yes` series. Their lighter visual shade comes exclusively from enclosing `/ExtGState` `/GS3` (`/ca = 0.300003`) or `/GS4` (`/ca = 0.289993`) applied at the `Do /FmXX` call site.
   - **Deterministic defense**: Always composite `(R, G, B, ca)` over the page background (`white`) when computing vector fill ink: `C_eff = ca * C_fill + (1 - ca) * 1.0`. Ignoring `/ca` collapses `Yes` and `Machine-readable` into one ink and misassigns `LDC/SIDS` row 6 (`13%`) to `Yes`.

3. **Trap 3 — Label Overhang, Neighboring Text BBox Overlap, and White-on-Gray Low Contrast**:
   - **37 of 114** printed labels extend past the right edge of their bar (`observations.csv: label_overhangs_mark = true`).
   - On Figure 2.36 row 6 (`OGD is available in real time`), all four dual-label cells (`14%`/`5%`, `16%`/`11%`, `19%`/`6%`, `19%`/`6%`) have **overlapping PDF text bounding boxes** (`0.42–0.77 pt`), and the `Machine-readable` labels sit **predominantly over the gray `No` bar** (e.g., `SIDS` `5%` at `x = 210.71..219.92` vs its `Machine-readable` bar at `x = 205.69..208.79`).
   - **10 labels** render `#ffffff` white glyphs overhanging onto `#dcddde` gray or light tints (severe on Fig 2.36 `SIDS` rows 5 & 8 `11%`, where raster OCR sees low-contrast white-on-gray `1%`).
   - **Deterministic defense**: Never assign a bar label to whichever bar contains the label's geometric center (`cx`). Pair left-aligned printed labels to colored segments strictly in left-to-right monotonic order anchored by `x0_label` relative to `x0_bar` (with font-color corroboration: white vs black).

4. **Trap 4 — Right-Truncated Track Width on Panel 5 (`LDC/SIDS`) in Figure 2.35**:
   - In Figure 2.35, Panels 1–4 (`SIDS..LDC/LLDCs`) all have exact track width **`61.30–61.31 pt`**, whereas Panel 5 (`LDC/SIDS`) has all ten `#dcddde` `No` bars truncated on the right at `x = 533.41` (width **`55.07 pt`**, `-6.23 pt` / `-10.2%`) while its cyan `Yes` bars remain scaled to the `61.30 pt` basis (`37.92 / 61.30 = 61.9%` vs printed `63%`, whereas `37.92 / 55.07 = 68.9%` — a **`+5.86 pp` bias**).
   - **Deterministic defense**: Treat explicitly printed observations as authoritative over bar-width ratios, and check panel-width uniformity across small multiples before computing geometric proportions.

---

## 5. Deterministic Classification Evidence (Engineering Question)

How a deterministic reader can separate the eight information classes on pages 102–103 from physical PDF/visual evidence alone (without domain heuristics):

| Class | Physical Evidence Observed on Pages 102–103 | Key Discriminating Signals |
| :--- | :--- | :--- |
| **Axis ticks** | **Zero numeric axis ticks exist** on either page. Only geometric category-boundary tick stubs exist (`2.0–2.1 pt` horizontal black strokes protruding left from the Panel 1 vertical spine at regular `dy` intervals). | Regular `dy` spacing equal to bar row pitch, attached to a vertical axis spine, no numeric text beside them. |
| **Axis titles** | **None exist** on any of the three figures. | Absence of centered text below/beside any graduated axis. |
| **Legend entries** | Repeated identical small-text tuples (`Yes`/`No` or `Yes`/`Machine-readable`/`No`, `5.08–6.40 pt`) horizontally aligned on a single baseline (`y = 146–151`, `453–461`, `422–431`) immediately above the bar plot and below each colored panel header, each preceded within `1–5 pt` to the left by a `2.1–3.6 × 3.0–4.0 pt` filled swatch whose composited `(RGB, ca)` matches a bar fill class in that column. | Repetition (`×5` across panels), tight swatch-to-word horizontal pairing (`dx <= 5 pt`), exact composited color match to bars directly underneath, and positioning inside the enclosing chart frame above row 1. |
| **Category labels** | Right-aligned 1- or 2-line text blocks (`FrutigerLTStd-Light 5.92–7.00 pt`, black) sharing an exact common right margin (`x1 ≈ 247.0` in Fig 2.34, `190.5` in Fig 2.35, `192.8` in Fig 2.36) immediately left (`2–5 pt`) of Panel 1's vertical spine, vertically centered on each bar row's `y_mid` (`|y_mid_label - y_mid_bar| < 2 pt`). | Common right-alignment edge, 1-to-1 vertical alignment with bar rows, located left of the vertical spine and inside the chart frame, non-numeric descriptive phrases. |
| **Printed observations** | Short integer-percentage tokens (`\d{1,3}%`, `4.23–7.00 pt`, `FrutigerLTStd-Light`) vertically centered inside bar rows (`|y_mid - y_mid_bar| < 1.5 pt`), left-aligned `~2.5–3.0 pt` inside a colored bar segment's left edge (`x0_label ≈ x0_bar + 2.8 pt`), rendered in high-contrast white or black ink depending on underlying bar luminance. | Inside the enclosing chart frame, aligned to bar row `y_mid`, anchored near a colored bar's `x0`, uniform `%` unit syntax across all 114 tokens, and monotonic count matching non-gray segments per cell. |
| **Annotations / notes / footnotes** | `Note: ...` and `* ...` below Figure 2.36 (`y = 585–613`, `7.00 pt`), positioned **outside** and directly below the chart's enclosing black frame (`y1_frame = 566.81`), sharing the column left margin (`x0 = 141.80`), with italic green lead-in (`Note:`) or leading cue (`*`). | Outside the chart frame below `Source:`, smaller (`7.00 pt`) than body prose (`9.50 pt`), left-aligned to body column, explicit cue prefix (`Note:`, `*`). |
| **Source notes** | `Source: 2024 United Nations E-Government Survey(s).` (`7.00 pt`), immediately below each chart's bottom frame border (`dy = 7–8 pt`), italic green `Source` prefix followed by black citation text. | Outside and directly beneath the chart frame (`dy < 12 pt`), smaller font (`7.00 pt`), italic colored `Source:` prefix. |
| **Decorative or explanatory numbers** | All numeric tokens outside the enclosing chart frames (see complete trap list below). | Outside the chart's `0.5 pt` enclosing rectangle (or rotated `-90°` in page bleed tab), different font size/color (`9.50 pt` body prose, `9.50 pt` green title, `9.00 pt` page folio, `5.54 pt` superscript), or embedded inside full prose sentences with no paired graphical bar. |

### Complete Inventory of Non-Observation Numbers That a Plausible Reader Could Misclassify

Every numeric token outside the 114 chart observations across both pages (all coordinates in [`elements.csv`](elements.csv)):

| PDF Page | Printed Token | Context | Location / Class | Why a Naive Reader Might Misclassify |
| :---: | :--- | :--- | :--- | :--- |
| 102 | `2` | `Chapter 2` (rotated `-90°`, white on green bleed tab) | `[594.21, 24.09, 604.88, 64.63]` running header | Standalone digit near top-right corner |
| 102 | `2` | `CHAPTER 2 • GLOBAL TRENDS IN E-GOVERNMENT` | `[347.43, 39.19, 351.32, 47.32]` running header | Standalone digit above Figure 2.34 |
| 102 | `2.34`, `2024` | Figure 2.34 title | `[98.65, 63.44..]` / `[308.69, 76.44..]` chart title | Decimal figure ID and year immediately above chart |
| 102 | `2024` | `Source: 2024 United Nations E-Government Surveys.` (×2) | `[91.44, 286.33..]` & `[91.65, 597.91..]` source note | Year directly below chart frames |
| 102 | `3`, `10`, `2`, `10`, `1`, `10` | `"about 3 out of 10 LLDCs, 2 out of 10 SIDS, and 1 out 10 LDCs."` | `y = 327.70..351.72` body prose | Quantitative summary ratios citing `LLDCs`, `SIDS`, `LDCs` directly between Fig 2.34 and Fig 2.35! |
| 102 | `2.35`, `2024` | Figure 2.35 title | `[98.86, 377.12..]` / `[187.59, 390.11..]` chart title | Decimal figure ID and year immediately above chart |
| 102 | `77` | Bottom-right page folio | `[535.42, 745.20, 545.43, 755.65]` page number | Standalone 2-digit integer |
| 102 | `193` (×2), `2024` | **Clipped invisible ghost text** (`193 UN Member States`, `EDGI 2024 levels`) | `y = 332.78`, `641.16`, `802.3` clipped ghost | Extracted by unclipped PDF text parsers; `193` collides with p102 prose |
| 103 | `2`, `2024` | `Chapter 2` tab & `2024 UN E-GOVERNMENT SURVEY` header | `[8.15, 60.34..]` & `[141.73, 38.84..]` running header | Top margin chrome |
| 103 | `16`, `9` | `"sustainable development goal 16⁹."` | `[491.15, 176.80..]` & superscript `[501.71, 177.28..]` body prose | Superscript `9` (`5.54 pt`) adjacent to `16` (`9.50 pt`) could fuse into `169`! |
| 103 | `63`, `81`, `50`, `68`, `3`, `10`, `5`, `10`, `70`, `2`, `10`, `2.36` | Body prose summarizing Figure 2.36 (`"between 63 and 81 per cent..."`, `"(see figure 2.36)."`) | `y = 232.84..347.84` body prose | Prose percentage ranges (`63`, `81`, `50`, `68`, `70`) directly echo Figure 2.36's actual percentages immediately above the chart! |
| 103 | `2.36` | Figure 2.36 title | `[98.37, 365.90, 116.85, 377.15]` chart title | Decimal figure ID |
| 103 | `2024` | `Source: 2024 United Nations E-Government Survey.` | `[165.92, 574.02, 181.49, 582.15]` source note | Year directly below chart frame |
| 103 | `78` | Bottom-left page folio | `[65.86, 745.20, 75.87, 755.65]` page number | Standalone 2-digit integer |
| 103 | `193`, `2024` | **Clipped invisible ghost text** (`193 UN Member States`, `EDGI 2024 levels`) | `y = 616.87`, `767.01` clipped ghost | Extracted by unclipped PDF text parsers in blank bottom margin |

**Strongest structural separator on these pages**: Every single chart element (subtitle, panel headers, legends, category labels, vertical spine, bars, and all 114 printed observations) sits **strictly inside a `0.5 pt` black enclosing frame rectangle** (`[68.03, 106.41, 544.00, 278.70]`, `[68.24, 420.91, 543.76, 590.28]`, `[67.75, 409.60, 543.97, 566.81]`), while every single non-observation number on both pages sits **strictly outside** those three frames. Inside the frames, **zero non-observation numbers appear anywhere** (not even a year, footnote digit, or axis tick). Combining active PDF clip-path filtering + enclosing-frame segmentation + bar-row alignment cleanly separates 114/114 true printed observations from 100% of non-observation numbers and ghost text.

---

## 6. Limitations of the Examination

1. **Print edition not separately audited**: The official UN Web version (`(Web version) E-Government Survey 2024 1392024.pdf`) was verified pixel-identical at 300 DPI to both ParseBench-2 extracts (`...1392024_p102.pdf`, `...1392024_p103.pdf`). The later October 2024 print-layout edition (`Print Version _E-Government Survey 2024 11_10_2024.pdf`) was not separately downloaded or audited.
2. **No external microdata consultation**: To preserve strict source independence on pages 102–103, the Survey's Technical Appendix country tables were not consulted. Accordingly, unprinted `LDC/SIDS` empty slots remain blank (`absent_mark_in_100pct_stack`), and the semantic wording tension between `Yes` and `Machine-readable` in Figure 2.36's notes is documented rather than resolved from external tables.
3. **Single-environment rendering**: Pixel equivalence and rendered sRGB hex values were verified via Poppler `pdftoppm` (`poppler-utils` on Ubuntu 24.04); ICC profile rendering in Adobe Acrobat or Apple CoreGraphics may differ by `±1–2` RGB code values without changing any class or legend attribution.
