# Champollion — Mathematical and Scientific Notation Recovery

Date: 2026-12-28
Branch: `champollion/mathematical-notation`
Machine: Linux x86_64 (`Intel(R) Xeon(R) CPU @ 2.30GHz`, 4 vCPU, 15 GiB RAM, kernel `6.18.65`). All timings and memory measurements below carry this Linux designation; the shortest remaining Apple M2 Mac mini (8 GB) check is listed in Section 5.

---

## 1. Revisions and Commit Order

| Role | Full Revision | Summary |
| --- | --- | --- |
| Original base (`main` at branch creation) | `71b0b2568d5d292c76b8026f98da0b5fd7ca2b0c` | Merge PR #131 (`fix/printed-schedule-boundaries`) |
| Commit 1 (liftable standalone) | `2f3688d9c7b61b390bb6444d7dd71d1043c2517f` | `parse`: TeX OMX math-extension font decoding (`CMEX`, `LMMathExtension`, `EUEX`, `TXEX`, `PXEX`), stacked-glyph word separation, horizontal rule bounds (`h <= 1.8 pt`, `w >= 2.8 pt`) |
| Commit 2 (depends on Commit 1) | `ae85437a1116db7fec9ff0410e44c521e4643e34` | `layout` + `studio` + `docs`: `Role::Formula`, `Formula`/`Expr`/`EquationLabel`/`FormulaDoubt` AST, bottom-up 2D fraction/radical/big-op/fence/script reconstruction, bitmap/fill fraction bars, `Tier::Review` doubt routing, Studio/speech wiring, `docs/PARSING_FOUNDATION.md` |
| Isolated latest-`main` compatibility check | `685858d` (`origin/main`, PR #133 `fix/tabular-glyph-evidence`) | Both commits apply cleanly via `git apply --3way`, compile cleanly, and pass `layout::math` (6/6) and `parse::symbols` (2/2) |

Useful cherry-pick order for Root: apply `2f3688d` first, then `ae85437`.

---

## 2. Claim, Root Cause Trace, Smallest Reproduction and Expected Result

### Claim

Deterministic page geometry (character bounding boxes, baselines, script runs, stroked horizontal rules, thin filled rectangles and 1-pixel-tall bitmap rules) recovers displayed mathematical notation into a structured expression tree (`Formula` / `Expr`), separates marginal equation numbers into `EquationLabel` without making them algebraic factors, routes doubtful subregions (`FormulaDoubt`) to `Tier::Review`, preserves exact one-to-one native word accounting (`Stats::accounted() == true`), and does not damage ordinary prose, underlined headings, currency amounts, ruled ledgers or charts.

### Root Cause Trace at Base `71b0b25`

1. `crates/librarian-core/src/layout.rs`: no `Role::Formula` variant existed; `guide.rs` mapped `RegionKind::Formula` to `Role::Paragraph`.
2. `crates/librarian-core/src/layout/reconstruct.rs`: `page.rules` fed only table grids (`lattice.rs`) and column cuts (`regions.rs`), ignoring horizontal fraction bars and radical vincula.
3. `crates/librarian-core/src/layout/text.rs::lines_from`: sorted words strictly by baseline `y`, collapsing `\frac{x+1}{y} (7)` into preceding prose as `... x + 1 (7) y` and scrambling `x + \frac{1}{y} (7)` into `1 x + (7) y`.
4. `crates/librarian-core/src/layout/regions.rs`: split vertically aligned right-margin equation numbers `(1)`–`(5)` into a separate column appended below later equations.
5. `crates/librarian-core/src/layout/marks.rs`: fraction bars with rule-to-baseline drop in `-0.08..=0.34` could falsely mark numerators as underlined.
6. `crates/librarian-native/src/parse.rs`: legacy TeX OMX math-extension fonts (`CMEX10`, `LMMathExtension`, `EUEX`, `TXEX`, `PXEX`) without `ToUnicode` maps yielded `U+FFFD` or ASCII collisions (`p`/`r` for `√`, `X` for `∑`, `Z` for `∫`), and vertically stacked limits or tall delimiters glued onto neighboring glyphs (`Xn`, `2`).
7. `dvips`/`ps2pdf`/MathType PDFs (observed on `opendataloader-bench` dev doc `01030000000145.pdf`): fraction bars and radical overbars are emitted as `0.48 pt`-tall 1-pixel bitmap `PdfPageObject::Image` objects, which `reconstruct.rs` previously ignored because `r.h < 14.0`.

### Smallest Reproduction and Expected Result

Run unit tests (no external assets required):

```bash
cargo test -p librarian-core --lib layout::math
cargo test -p librarian-native --lib parse::symbols
```

Expected: 6/6 tests pass in `layout::math` (opening pair distinction + isolated `(7)` label, prose underline and `$12.50` rejection, 1px bitmap image fraction bar + left-margin `(4.1)` label, undecodable `\u{FFFD}` -> `FormulaDoubt` + `Tier::Review` routing region, parallel chart gridline and bare-number stack rejection, and nested fraction inside an indexed radical `\sqrt[3]{\frac{x + 1}{y}}`) and 2/2 tests pass in `parse::symbols`.

On the opening pair PDFs (Setting 1: `\frac{x+1}{y} (7)`, Setting 2: `x+\frac{1}{y} (7)`, each with surrounding prose referencing equation `(7)`, `$12.50`, and a ruled `booktabs` ledger):

- Base `71b0b25`: Setting 1 collapses into prior prose (`...scale factor. x + 1 (7) y`); Setting 2 emits `1 x + (7) y`.
- Candidate `ae85437` (`librarian parse`, `librarian rip`, `librarian studio export --text-only`, `librarian studio transcript`):
  - Setting 1 emits `$$\frac{x + 1}{y} \tag{7}$$` with `Formula.label = { text: "(7)", key: "7", words: [..] }` disjoint from `Formula.tree` words.
  - Setting 2 emits `$$x + \frac{1}{y} \tag{7}$$` with `Formula.label = { text: "(7)", key: "7", words: [..] }` disjoint from `Formula.tree` words.
  - Surrounding prose, equation `(7)` reference, `$12.50`, and the ruled ledger table remain untouched (`Stats::accounted() == true`).

---

## 3. Exact Commands, Assets, Versions, Input Digests and Scorer

### Toolchain Versions

- Rust / Cargo: `rustc 1.96.0 (ac68faa20 2026-05-25)`, `cargo 1.96.0 (30a34c682 2026-05-25)`
- Python: `3.12.16`
- TeX Live (controlled fixtures and independent visual re-render check): `pdfTeX 3.141592653-2.6-1.40.25 (TeX Live 2023/Debian)`
- Ghostscript (outlined PDF generation `-dNoOutputFonts`): `10.02.1`
- Tesseract (raster/outlined OCR control): `5.3.4`
- PDFium (Linux x64 8066, external to repo): `libpdfium.so` SHA-256 `7670b3c597b02dfa3f98b23b49c3bb52536312f1ea686b739321731b6011f5a9` (archive SHA-256 `0b43f405477cf2cfc4dbff06905093c3309756c6bca1fb9da99234a2ca97fed2`)

### Benchmark Corpus and External Assets (Kept Outside Git)

- `opendataloader-bench` commit: `7af1d8f4d0c09f51ea1a5c6ba5f66e993286d109`
  - PDFs digest (`report.json`): `2bfcd9dc7438598686530ab99d1a619111342f713915e55a20587221f4d4ef1e` (200 PDFs: 100 odd-numbered development, 100 even-numbered holdout; holdout never inspected individually)
  - Ground truth digest: `38d7a0aae087998046d4f1739bd96a1f9e2342055a8861771214eb77b9cac8ac`
  - Independent scorer: `tools/bench/score.py` SHA-256 `d7b3688d004bc288e9d379325cf5435c1e594df2123b5f1c9e75535c66c1764d`
  - Runner: `tools/bench/benchmark.py` SHA-256 `8b669be300144b5c20c3d63748c1084860452951096d5e16aadf9ff79a81f93f`
- Fresh external arXiv PDFs (Dec 2026, paired with their `.src.tar.gz` LaTeX sources):
  - `2612.41339v1.pdf` (math.NA, 20p): SHA-256 `c492d9f5aa12eea49d520980c84a2e5b95b012b36543fe999bc97d330834f2c3`
  - `2612.41360v1.pdf` (physics.chem-ph, 54p): SHA-256 `dea5cd9b611ac9e578ea17767923d61793b758479e555e346bfe8e9025a41e56`
  - `2612.41387v1.pdf` (stat.ME, 5p): SHA-256 `17446ffdc60d33732a1cfd4c5c6b9060ea8e3dc9b227d14f244ab97a7a6aef20`
  - `2612.41414v1.pdf` (math.NA, 28p): SHA-256 `4a878fff0645f7b294eedae5f3ee544b69a94a27ea1096f4de308919d8cb1413`
- Controlled specimens (generated locally outside Git):
  - `setting1_cm_11pt.pdf`: `ea32d42efee46bd227f785799338b8e159d9c4dbeb95c734648885da2c6ea146`
  - `setting2_cm_11pt.pdf`: `bb06f98edb19812b99a9e0b4b936d3f1b8ac4645ad9b3c0a59b995cc1749c923`
  - `extended_math.pdf`: `182ded56b7adbcee1f44385b2a8acb13409d96ca9a6969534a0ca422e94b3095`
  - `negative_controls.pdf`: `2f371b3fbe4ef8f037f9dff9a05bf74233a7fc32a93fd8472fdc251d06275123`
  - `opening_pair.docx`: `abac3f3ab31d189ad176f6ce37df02c0ef6d7cc471bf1659501aa6d48a375240`

### Exact Commands

```bash
# Fast-release build (disables workspace thin-LTO to keep build time bounded)
CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16 \
  cargo build --bin librarian --release

# Unit tests, formatting and lint
cargo fmt --all -- --check
cargo clippy -p librarian-core -p librarian-native -p librarian-cli --all-targets -- -D warnings
cargo test -p librarian-core --lib
cargo test -p librarian-native --lib

# Official opendataloader-bench comparison (200 PDFs, independent scorer)
python3 tools/bench/benchmark.py \
  --librarian ./target/release/librarian \
  --bench /path/to/opendataloader-bench \
  --out /path/to/out_dir \
  --pdfium /path/to/libpdfium.so \
  --compare nutrient=/path/to/opendataloader-bench/prediction/nutrient/markdown \
  --compare odl=/path/to/opendataloader-bench/prediction/opendataloader/markdown

# Robustness sweep (232 PDFs / 335 pages across benchmark + fixtures + arXiv)
python3 tools/bench/sweep.py \
  --librarian ./target/debug/librarian \
  --pdfium /path/to/libpdfium.so \
  /path/to/opendataloader-bench/pdfs /path/to/fixtures /path/to/arxiv
```

---

## 4. Paired Outcomes, Adverse Cases, Counterexample, Cost and Untested Territory

### 4.1 `opendataloader-bench` (200 PDFs, Independent Scorer)

Identical settings (`--plain --furniture --words`) on base `71b0b25` and candidate `ae85437` (fast-release and debug binaries match to the fifth decimal place; candidate Markdown digest `c3a08129cc93d2a1112b856cc8ceaf622117ae5e1a2109ee36ca99cb0a06b32b`):

| Split | Engine | Overall | NID | TEDS | MHS |
| --- | --- | --- | --- | --- | --- |
| Development (100, odd) | Base `71b0b25` | `0.93686` | `0.94110` | `0.98187` (17) | `0.91597` (63) |
| Development (100, odd) | Candidate `ae85437` | `0.93763` (**+0.00077**) | `0.94200` (+0.00090) | `0.98187` (0.00000) | `0.91699` (+0.00102) |
| Development (100, odd) | Nutrient | `0.87624` | `0.92279` | `0.71768` (17) | `0.79859` (63) |
| Development (100, odd) | OpenDataLoader | `0.83795` | `0.90148` | `0.55917` (17) | `0.74865` (63) |
| Holdout (100, even, aggregate only) | Base `71b0b25` | `0.89112` | `0.92943` | `0.74547` (25) | `0.81750` (44) |
| Holdout (100, even, aggregate only) | Candidate `ae85437` | `0.89146` (**+0.00034**) | `0.92983` (+0.00040) | `0.74547` (0.00000) | `0.81769` (+0.00019) |
| Holdout (100, even, aggregate only) | Nutrient | `0.89390` | `0.92722` | `0.70151` (25) | `0.84827` (44) |
| Holdout (100, even, aggregate only) | OpenDataLoader | `0.82447` | `0.90315` | `0.44076` (25) | `0.72636` (44) |
| All (200) | Base `71b0b25` | `0.91399` | `0.93526` | `0.84116` (42) | `0.87548` (107) |
| All (200) | Candidate `ae85437` | `0.91454` (**+0.00055**) | `0.93591` (+0.00065) | `0.84116` (0.00000) | `0.87616` (+0.00068) |

- Per-document development deltas (odd-numbered only): **4 changed, 4 gains, 0 losses**:
  - `01030000000145`: `0.9270 -> 0.9647` (`+0.0377`; recovered 4 displayed formulas via 1px bitmap `page.images` fraction bars, including `(4.1)`)
  - `01030000000143`: `0.9584 -> 0.9778` (`+0.0195`; recovered both difference-quotient / derivative-limit equations)
  - `01030000000031`: `0.9622 -> 0.9725` (`+0.0103`; recovered `\lim \frac{P_{LL}}{P_{LH} + P_{HL}}` and label `(13)`)
  - `01030000000033`: `0.9741 -> 0.9836` (`+0.0095`; recovered Euler–Lagrange equation)
- Formula counts across the 200-PDF corpus: 8 formulas in dev, 6 formulas in holdout (aggregate count only), **0 accounting failures** across all 200 JSON outputs.
- Robustness sweep (`tools/bench/sweep.py` across 232 PDFs / 335 pages): **232/232 parsed, 0 crashes, 0 accounting failures**.

### 4.2 Controlled Specimens, Visual Re-Render Check and Route Separation

| Route / Specimen Set | Base `71b0b25` | Candidate `ae85437` | Accounting |
| --- | --- | --- | --- |
| Opening pair, live PDF (10 variations: CM 11pt, Times 10pt, Palatino 12pt, thick 1.1pt rule, `\small`) | 0/10 (`x + 1 (7) y`, `1 x + (7) y`) | **10/10 exact** (`\frac{x + 1}{y}`, `x + \frac{1}{y}`, isolated label `'7'`, `$12.50` and ledger intact) | 10/10 `true` |
| Extended notation (`extended_math.pdf`: nested fractions, negative exponents, `\sqrt` and `\sqrt[3]{\frac{x+1}{y}}`, `\sum_{i=1}^n`, `\int_0^\infty e^{-\lambda t} dt`, `\left(\frac{x+1}{y}\right)^2 + \alpha\beta`, chemistry/scientific notation) | 0/5 equations (28 broken paragraphs, `(1)`–`(5)` detached into separate column, `CMEX10` garbled) | **5/5 equations exact** + `6.022 × 10<sup>23</sup> mol<sup>−1</sup>`, `H<sub>2</sub>SO<sub>4</sub>`, `Fe<sup>3+</sup>` intact | `true` |
| Non-mathematical negative controls (`negative_controls.pdf`: legal `(1)`, underlined `Payment Terms.` and `Summary of Charges` above prose, `$12.50^1` footnote, `12/27/2026`, `3/4 inch`, ruled ledger, footnote rule) | 0 formulas | **0 formulas**; both `<u>Payment Terms.</u>` and `<u>Summary of Charges</u>`, `$12.50<sup>1</sup>`, and ledger table preserved | `true` |
| Word OMML (`opening_pair.docx`) | Emits `$$\frac{x+1}{y}$$` and `$$x+\frac{1}{y}$$` | Unchanged (existing Office OMML reader preserved) | `true` |
| Studio end-to-end (`rip`, `studio inspect`, `studio export --text-only`, `studio verify`, `studio transcript`) | Same scramble as `parse` | `blocks.json` persists `Formula`; `raw.md`, `text.md` and `transcript` emit exact `$$\frac{x + 1}{y} \tag{7}$$` and `$$x + \frac{1}{y} \tag{7}$$` | `true` |
| Outlined PDF (`-dNoOutputFonts`, native) | 0 words, 5 rules, `Tier::Ocr` | 0 words, 5 rules (`rule[0]` width `25.90 pt` vs `6.61 pt` survives), `Tier::Ocr` | `true` |
| Outlined / Raster PDF with `--ocr` (Tesseract) | Scrambled math (`x 41 / - (7) y`, `ut (7) y`), `Tier::Review` | Same Tesseract limitation; prose and `$12.50` recover, stacked fraction requires optical formula OCR (see Section 4.5) | `true` |

**Independent visual re-render registration (200 DPI `pdflatex` + `pdftoppm` on `setting1_cm_11pt.pdf` and `setting2_cm_11pt.pdf`)**:

| Source crop vs Re-rendered recovered LaTeX | Exact Pixel IoU | 1px-Tolerant Match | Best Translation Shift |
| --- | --- | --- | --- |
| Setting 1 vs recovered Setting 1 (MATCH) | `0.7420` | `1.0000` | `(0, 0)` |
| Setting 1 vs recovered Setting 2 (WRONG) | `0.1422` | `0.3264` | `(-2, 0)` |
| Setting 2 vs recovered Setting 1 (WRONG) | `0.1556` | `0.3434` | `(4, -1)` |
| Setting 2 vs recovered Setting 2 (MATCH) | `0.7330` | `1.0000` | `(0, 0)` |

### 4.3 Fresh External Papers (Dec 2026 arXiv PDFs Checked Against Author `.tex` Sources)

| Paper (Subject, Pages) | Accounting | `U+FFFD` Base -> Cand | Recovered Formulas | Labelled | `FormulaDoubt` -> `Tier::Review` | Spot-Check vs `.tex` Source |
| --- | --- | --- | --- | --- | --- | --- |
| `2612.41339v1` (math.NA, 20p) | `true` | `0 -> 0` | 12 | 2 | 0 | p. 9 `arcosh\left(\frac{1+\delta^{1/p}}{1-\delta^{1/p}}\right)` and p. 13 `(5.2)` `\gamma_j(\mu_j)=\frac{1}{2}+1.8e^{i\pi\mu_j}` exact; **counterexample on p. 12** (below) |
| `2612.41360v1` (physics.chem-ph, 54p) | `true` | `31 -> 1` | 25 | 21 | 0 | p. 7 `(3)` `U(b,a)=G(b-a)+\sum_\alpha\int_a^b du f_\alpha(u;\theta_\alpha)G(b-u)V_\alpha U(u,a)` exact; `LMMathExtension` decoding removed 30 of 31 `U+FFFD` glyphs |
| `2612.41387v1` (stat.ME, 5p) | `true` | `0 -> 0` | 1 | 1 | 0 | p. 2 `(2)` `FDR_P(R) = E_{X\sim P}[FDP_P(R(X))] = E_{X\sim P}\left[\frac{|R(X)\cap H_0(P)|}{\max\{|R(X)|,1\}}\right]` exact |
| `2612.41414v1` (math.NA, 28p) | `true` | `12 -> 12` | 60 | 10 | 1 | p. 5 `(29)` `B_U(a,y,h)=y+\sum_{\tau\in T_U}\frac{h^{|\tau|}}{\sigma(\tau)}a(\tau)F(\tau)(y)` exact; p. 11 undecodable glyph inside multi-sum surfaced exact `FormulaDoubt` box `{x: 200.1, y: 445.1, w: 96.3, h: 7.0}` to `Tier::Review` |

### 4.4 Adverse Cases, Bugs Found During Development and Honest Counterexample

- **Fixed during development**:
  1. `ToUnicode`-mapped `CMEX10` fonts (seen on `2612.41387v1` and `2612.41339v1`) initially remapped ASCII `[` (`0x5B`) to `⋃`; fixed by scanning each page for non-ASCII Unicode math glyphs before applying legacy OMX fallback and respecting variation-selector sequences.
  2. Chart bar edges (`01030000000037`) and parallel horizontal chart gridlines (`01030000000071`) with bare space-separated numbers initially produced false fractions (`\frac{2 2 1}{5 2 1}` and `\frac{21 16}{9}`); fixed by rejecting filled-bar edges, stacks of `>= 3` aligned wide parallel rules (`w >= 0.35 * page.width`), and bare multi-number rows.
- **Open counterexample (inspectable in `2612.41339v1.pdf`, page 12)**:
  - Author TeX: `Q := t^{-1/2}\bigl[T, b, \underbrace{k^{-1/2}F,\ldots,k^{-1/2}F}_{k\text{ copies}}\bigr]^\top`.
  - TeX renders `\underbrace` as four brace corner glyphs (`⏞`/`⏟`) joined by a thin horizontal rule segment, with `k^{-1/2} F` directly above and `k copies` directly below. `find_math_rules` currently treats that horizontal extension segment as a fraction bar (`\frac{k^{-1/2} F,.}{k}_{copies}`).
  - Fix direction (held for follow-up): reject horizontal rules whose left or right endpoints abut horizontal brace-piece glyphs (`⏞`, `⏟`, `⎧`, `⎨`, `⎩`, etc.) and emit an `\underbrace`/`\overbrace` AST node instead.
- **Other known limits**:
  - Multi-row matrices, `cases` environments, aligned multi-line `align` blocks without a connecting rule, and inline-only display equations (no horizontal rule or tall big operator, e.g. `E = mc^2` on a centered line) remain ordinary paragraphs unless they contain a fraction bar, radical vinculum, or tall display big operator.
  - Some dvips/ps2pdf equations with a narrow fraction beside a radical (`01030000000145` Eq. 3 `\frac{1}{\sqrt{w}}`) can still miss the outer fraction bar if its bitmap width falls below rule-overlap thresholds.

### 4.5 Cost, Storage and Outside Model Survey

**Paired Linux x86_64 fast-release measurements** (`CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16`, 200 `opendataloader-bench` PDFs, `-j 1` single worker):

| Metric | Base `71b0b25` | Candidate `ae85437` | Delta |
| --- | --- | --- | --- |
| Wall time (200 PDFs, `-j 1`) | `5.746 s` | `6.093 s` | `+0.347 s` (`+1.7 ms/doc`) |
| Wall time (200 PDFs, default parallel in `benchmark.py`) | — | `2.960 s` | — |
| Internal `layout` stage (200 pages) | `652.9 ms` (`3.26 ms/p`) | `673.2 ms` (`3.37 ms/p`) | `+0.11 ms/page` |
| Peak RSS (`ru_maxrss`, `-j 1`) | `68.6 MiB` | `70.5 MiB` | `+1.9 MiB` |
| Single-page cold start (`setting1_cm_11pt.pdf`, median of 3) | `46.4 ms` | `44.6 ms` | `-1.8 ms` (noise) |
| Release binary size | `63,354,168 B` (`60.4 MiB`) | `64,078,344 B` (`61.1 MiB`) | `+707 KiB` |
| Extra model weights / runtime dependencies / network calls | `0 B` / none / `0` | `0 B` / none / `0` | `0` |

**Where an optical formula model earns its cost (outlined and raster pages only)**:

- On native-text PDFs, deterministic geometry costs `+0.11 ms/page` and `0 B` of model weights while giving exact word-level provenance.
- On outlined (`-dNoOutputFonts`) and raster PDFs, Tesseract alone fails on stacked fractions (`x 41 / - (7) y`, `ut (7) y`) even when vector fraction bars survive.
- Surveyed compact local ONNX/CPU candidates suitable for an 8 GB M2 Mac mini (for a future opt-in optical crop pass gated strictly on `Tier::Ocr` / `FormulaDoubt` crops, not shipped in this branch):
  - `Texo` (20M params, arXiv:2602.17189, Feb 2026) — smallest modern printed-formula ViT/decoder.
  - `pix2text-mfr` / `pix2text-mfr-int8-kv` (MIT code, ONNX Runtime compatible with Librarian's existing `ort` dependency).
  - `UniMERNet` (`opendatalab/UniMERNet`, 107M–325M, Apache-2.0) and `LaTeX-OCR` (`lukas-blecher/LaTeX-OCR`, MIT) — heavier; verify weight/dataset redistribution terms before any shipping bundle.

### 4.6 Untested Territory

- Apple M2 Mac mini (arm64 macOS) timing, memory and native Apple Vision OCR interaction.
- Real scanned engineering/laboratory manuals and handwritten or degraded low-DPI scans (beyond the clean 200 DPI rasterized control fixtures).
- `parse --structure` (Heron + TableFormer ONNX models) interaction with `Role::Formula` regions (structure model assets were not installed in this VM; `guide.rs` continues to leave `RegionKind::Formula` handling unchanged when `--structure` is active).
- Rotated-page display formulas in real PDFs (unit-tested coordinate mapping in `Formula::map_rects`, not yet exercised on a rotated landscape arXiv page).

---

## 5. Conflicting Files, Dependencies and Remaining Mac Check

### Overlap With Latest `origin/main` (`685858d`)

Between original base `71b0b25` and current `origin/main` `685858d`, only **three** files modified by this branch were also touched on `main`:

1. `crates/librarian-core/src/layout.rs` (additive re-exports + `Role::Formula` + `Element.formula`)
2. `crates/librarian-native/src/parse.rs` (line-offset shift from PR #133 `fix/tabular-glyph-evidence`; applies cleanly with `git apply --3way`)
3. `docs/PARSING_FOUNDATION.md`

Verified in an isolated detached worktree at `685858d`: clean 3-way apply with zero conflict markers, builds cleanly, passes `layout::math` (6/6) and `parse::symbols` (2/2).

### Peer Branch Note

- `claude/sleepy-galileo-wvmojh` (`096d745`) previously experimented with `layout.patch::number_formulas()`, which appended marginal equation numbers directly onto `panes[formula].words`. This branch instead keeps `EquationLabel` strictly disjoint from `Formula.tree` so equation numbers never enter algebraic syntax while remaining single-owner words on `Element` and addressable as cross-reference destinations for Linnaeus.

### New Dependencies

None. Zero new crates, zero external models, zero runtime assets.

### Shortest Remaining Mac Check for Root (Apple M2 Mac mini, 8 GB)

```bash
git fetch origin champollion/mathematical-notation
git checkout --detach origin/champollion/mathematical-notation
cargo test -p librarian-core --lib layout::math
cargo test -p librarian-native --lib parse::symbols
cargo build --bin librarian --release
python3 tools/bench/benchmark.py \
  --librarian ./target/release/librarian \
  --bench /path/to/opendataloader-bench \
  --out /tmp/champollion-mac-check
```

Confirm on macOS arm64: `opendataloader-bench` reproduces dev `0.93763` / holdout `0.89146`, wall time and peak RSS remain within ~2 MiB / <0.5 ms per page of `main`, and `librarian rip` + `librarian studio export` on a sample arXiv PDF emits `$$...$$` cleanly.

---

## 6. Disposition of Each Part

| Part | Revision | Recommendation | Notes |
| --- | --- | --- | --- |
| TeX OMX math-extension font decoder + stacked-glyph word split + horizontal rule bounds (`symbols.rs`, `parse.rs`) | `2f3688d` | **Adopt** | Standalone win; eliminates 30/31 `U+FFFD` glyphs on `2612.41360v1` with zero regressions across 232 PDFs |
| Deterministic display formula recovery (`math.rs`, `Role::Formula`, `Formula`/`Expr`/`EquationLabel`/`FormulaDoubt`, `marks.rs` underline guard, `Tier::Review` doubt routing, Studio/speech wiring, `docs/PARSING_FOUNDATION.md`) | `ae85437` | **Adopt** | 10/10 opening pair, 5/5 extended math, 0 false positives on negative controls, `+0.00077` dev (4 gains / 0 losses) and `+0.00034` aggregate holdout on `opendataloader-bench`, 0 crashes / 0 accounting failures across 232 PDFs, `+0.11 ms/page` |
| `\underbrace` / `\overbrace` horizontal brace-extension exclusion and node recovery | Follow-up | **Hold for review / next iteration** | Counterexample recorded on `2612.41339v1` p. 12 |
| Local ONNX optical formula reader for outlined / raster `Tier::Ocr` and `FormulaDoubt` crops (`Texo` / `pix2text-mfr-int8-kv`) | Surveyed only | **Hold for review** | Only justified on outlined/scanned crops where no native text layer survives; evaluate license/redistribution and 8 GB Mac budget before bundling |

---

## 7. Round 2 Follow-up Investigation (`94ce435..593e982`)

The Round 1 baseline (`94ce435`) remains intact in branch history. Round 2 builds on it with four separable commits (starting by adopting Root's PR #138 commit `476a907` unchanged).

### 7.1 Commit Sequence on Top of `94ce435`

| Order | Commit | Scope | Disposition |
| --- | --- | --- | --- |
| 0 | `94ce435` | Round 1 baseline and initial handoff (preserved intact) | Comparison baseline |
| 1 | `476a907` | Root PR #138: match OMX text/display operator pairs to TeX symbols (`14/28 -> 28/28`) | **Adopted** |
| 2 | `7048d53` | Spoken math exponent/subscript scope (`end power`, `end subscript`), indexed roots, brace annotations, inline HTML `<sup>`/`<sub>`, and `docs/RUST_FOUNDATION.md` | **Adopt** |
| 3 | `b6d2fdb` | Safe lazy per-font OMX `/ToUnicode` CMap reader (including `/ObjStm`), slot-0 `Option<char>` guard (per PR #138), `cmex10` horizontal brace tips (`0x7a..0x7d`), Adobe/Apple Symbol PUA extensible delimiters (`U+F8EB..=U+F8FE`), standalone `√` flushing, and Studio intra-word mathematical scripts | **Adopt** |
| 4 | `593e982` | `Expr::Brace` (`\underbrace`/`\overbrace`), degraded brace & bare-rule prose-label `FormulaDoubt` -> `Tier::Review`, recursive nested power towers (`x^{2^{n}}`), radical-first single-vinculum matching (`\frac{1}{\sqrt{w}}`), decimal-join formatting (`5.6`), overbar non-blocking (`\frac{SD}{\bar{X}}`), two-column formula isolation, numbered linear display equations, and `docs/PARSING_FOUNDATION.md` | **Adopt** |

### 7.2 Inquiry 1 — Spoken Exponent Scope, Nested Powers, and Studio Script Path

**Prediction confirmed at `94ce435`:** setting `\frac{x^{n+1}}{y} (7)` (value `8` at `x=2, n=3, y=2`) and `\frac{x^{n}+1}{y} (7)` (value `4.5`) in real PDFs (Computer Modern and Times) stayed distinct through PDFium glyphs, `layout::math`, `.md`, and Studio, **but** collapsed identically in `crates/librarian-native/src/export/edition/text/math.rs::speak()`:

- Before (`94ce435`): both spoke `"fraction x to the power of n plus 1 over y, end fraction equation 7"`.
- In addition, `export/edition/text.rs::listenable()` concatenated inline HTML scripts (`10<sup>23</sup>` -> `1023`, `$12.50<sup>1</sup>` -> `$12.501`), `layout/math.rs` emitted invalid double superscripts for power towers (`x^{2}^{n}` instead of `x^{2^{n}}`), and `parse.rs` dropped intra-word `Word.scripts` in `studio` mode (`y_{i+1}` -> `yi+1`, `10^{-3}` -> `10-3` in `librarian studio transcript`).

**Command path trace:**
- `librarian parse` -> `parse::pdfium` -> `parse::extract_page` -> `layout::reconstruct` (`layout::math`) -> `markdown::render` + `.layout.json`.
- `librarian studio transcript` / Studio project -> `parse::parse_open(..., studio=true)` -> `layout::reconstruct` -> `studio::reading` (`Role::Formula` emits `layout::math::format_markdown`).
- `librarian export ID --format txt` -> `export::edition::export` -> `export::edition::text::listenable` -> `pulldown_cmark` (`ENABLE_MATH`) -> `export::edition::text::math::speak` (display/inline math) + `speak_html_script` (inline `<sup>`/`<sub>`).

**After (`7048d53`, `b6d2fdb`, `593e982`):**
- `\frac{x^{n+1}}{y} \tag{7}` -> `"fraction x to the power of n plus 1, end power over y, end fraction, equation 7"` (`8`).
- `\frac{x^{n}+1}{y} \tag{7}` -> `"fraction x to the power of n, end power plus 1 over y, end fraction, equation 7"` (`4.5`).
- Short powers stay pleasant: `x^2` -> `"x squared"`, `x^3` -> `"x cubed"`, `\frac{x^n}{y}` -> `"fraction x to the power of n over y, end fraction"`.
- Nested towers (`x^{2^{n}} + 1`), subscripts (`y_{i+1} + y_{i} + 1`), scientific notation (`6.022 × 10^{-3}`), and Studio transcripts (`exp_plus_in`, `exp_plus_out`, `exp_nested`, `exp_units`) match `librarian parse` byte-for-byte. Inline `<sup>`/`<sub>` preserves ordinals (`2nd`), chemical subscripts (`H subscript 2, end subscript`), units (`mol to the power of minus 1, end power`), and currency footnotes (`$12.50 superscript 1, end superscript`). Unknown commands fail closed to `"Formula in source notation, ..."`.

### 7.3 Inquiry 2 — Horizontal Braces, Radical-in-Denominator, and OMX `/ToUnicode` Leakage

**A. `\underbrace` / `\overbrace` and degraded-rule doubt routing (`593e982`):**
- Original counterexample `2612.41339v1.pdf` p. 12 now emits exact `Q := t^{-1/2} [T, b, \underbrace{k^{-1/2} F,..., k^{-1/2} F}_{k copies} ]_{⊤} \in R^{(n+1+kn)\times n}.` with zero invented division.
- Controlled brace fixtures across four typefaces (Computer Modern, Latin Modern, Times, Palatino) recover `\underbrace{\frac{x + 1}{y}}_{ratio} + \underbrace{a + b}_{k copies}` identically with 0 doubts and exact word accounting.
- Narrow fraction over radical + decimal numerator (`\frac{1}{\sqrt{w}} = \frac{\ln(\mathrm{Re}\sqrt{w}) + 14 - \frac{5.6}{k}}{k}`) is preserved in both controlled fixtures and `opendataloader-bench` dev doc `01030000000145` (`+0.00242` over Round 1, `+0.04013` over base `71b0b25`).
- Progressively degraded bare horizontal rules over smaller prose annotations (`k copies`) and incomplete horizontal brace pieces emit `FormulaDoubt` boxes and raise the page to `Tier::Review`.

**B. OMX `unicode_math_ext` page-leakage suspicion confirmed and fixed (`b6d2fdb`):**
- Controlled A/B test on minimal PDFs with identical `/ToUnicode`-mapped `<5B> -> <005B>` `[` in `CMEX10`: at `94ce435`, adding or removing a distant `∑` on the same page flipped `[` between `[` and `⋃`.
- Fixed in `parse.rs` with a zero-`unsafe`, zero-dependency lazy `OmxToUnicode` reader (decompresses PDF `/ToUnicode` CMap streams via `flate2`, including `/ObjStm` compressed object streams, only when a math-extension font appears) plus Root's PR #138 `Option<char>` guard distinguishing unavailable glyphs (`None`) from genuine CMEX10 slot `0x00` (`Some('\0')`). Both A/B copies now emit identical `'Interval [ 0, 1] is closed.'`, and `2612.41360v1.pdf` p. 8 Eq. `(6)` recovers `\left[\prod_{\alpha} ...\right]`.

### 7.4 Inquiry 3 — Complete-Page Formula Audit (Author `.tex` + Fresh Non-Math Publishers)

**A. Four arXiv papers vs author `.tex` display environments (`218` display envs, `~262` rows, `109` numbered):**

| Paper | Author `.tex` display envs (numbered) | Round 1 (`94ce435`) formulas (labeled) | Round 2 (`593e982`) formulas (labeled) | Accounting |
| --- | --- | --- | --- | --- |
| `2612.41339v1` | `68` (`18`) | `13` (`2`) | `29` (`18`) | `chars_in == chars_out + hyphens`, `0` unassigned/dup |
| `2612.41360v1` | `45` (`44`) | `27` (`21`) | `40` (`34`) | Exact |
| `2612.41387v1` | `3` (`3`) | `1` (`1`) | `2` (`2`) | Exact |
| `2612.41414v1` | `102` (`44`) | `61` (`10`) | `109` (`58`) | Exact |
| **Total** | **`218` (`109`)** | **`102` (`34`)** | **`180` (`112`)** | **4/4 exact** |

**B. Blind complete-page audit on fresh non-mathematics-department PDFs** (11 complete pages marked from rendered PNGs before running Librarian; 4 non-LaTeX producers; 26 actual display formulas, 11 with marginal labels, plus 2 negative-control pages):

| Document (Producer / Typesetter) | Audited pages | Actual display formulas (labeled) | Before Inquiry 3 fixes (`found / faithful / labels / doubts`) | After `593e982` (`found / faithful / labels / doubts`) | Key findings & remaining failure modes |
| --- | --- | --- | --- | --- | --- |
| EPA ISM02.4 Lab Equations (Acrobat Distiller 11 / Word) | 2, 3, 4, 6 | `13` (`0`) | `9 / 7 / 0 / 0` | `12 / 11 / 0 / 0` | Fixed `%RSD = SD/X` (overbar non-blocking) and `\bar{X} = \sum X_i / n` (full numerator coverage). Remaining: EQ. 3 vector-drawn `√` (no `√` glyph -> silent variance instead of SD); Word `CambriaMath` ToUnicode emits Ethiopic `ሺ`/`ሻ` for `(`/`)`; unnumbered linear `Mass (ug)` stays prose. |
| NIST TN 1297 Uncertainty (Acrobat Distiller 3.01 / Power Mac, 2-col) | 14, 15 | `7` (`7`) | `1 / 0 / 0 / 2` | `6 / 4 / 4 / 4` | Two-column isolation eliminated cross-column bleed (`Appendix B` no longer swallowed into `(A-3)`) and lifted recovery from `1/7` to `6/7`; Apple Symbol PUA `\uf8eb..\uf8f8` decoded to `⎛⎜⎝ ⎞⎟⎠`. Remaining: 2-line equations `(A-3)`, `(A-5)` split into two bands; `(A-7)` unanchored when `√` has no rule. |
| NIST 1997 Dimensional Calibration (Acrobat Distiller 3.0 / Win, 2-col) | 4, 13 (neg), 16 | `4` (`4`) | `0 / 0 / 0 / 0` | `2 / 0 / 2 / 0` | Numbered linear equations `(1)` and `(11)` now recovered with `0` false positives on Table 3/4/6 (p. 13). **Critical font finding:** unmapped Linotype `MathematicalPi-One`/`Three` (`uni=no`) maps `° -> 8` (`20 8C`), `µ -> m` (`0.009 mm` — 1000× unit error!), `× -> 3` (`0.08310–6`). |
| Post Falls Fuel/Asphalt Contract (MS Print to PDF, 2026) | 3, 5 (neg) | `2` (`0`) | `0 / 0 / 0 / 0` | `0 / 0 / 0 / 0` | `0` false positives on underlined `$80,000` clause and redline strike-outs; unnumbered linear `APA = (CAI - 1.10 BAI) x Q x (1+T)` stays faithful verbatim prose (no sign or decimal loss). |
| **Total (blind non-math audit)** | **11 pages** | **`26` (`11`)** | **`10 / 7 / 0 / 2` (`0` FP)** | **`20 / 15 / 6 / 4` (`0` FP)** | **4/4 exact accounting; `0` invented formulas; cross-column bleed `1 -> 0`.** |

### 7.5 Inquiry 4 — When the Type Disappears (Outlined, Raster, and 1987 Scan Bench Trial)

Benchmarked three approaches outside Git on original, outlined (`-dNoOutputFonts`), and 300 DPI raster copies of both equation pairs (`\frac{x+1}{y}` vs `x+\frac{1}{y}`, and `\frac{x^{n+1}}{y}` vs `\frac{x^{n}+1}{y}`), plus EPA p. 2 EQ. 3 (vector `√`), NIST TN 1297 p. 15 `(B-1)`, and the real 1987 scanned NASA Shuttle/Spacelab Contamination Handbook (`19870009168.pdf`, p. 67):

1. **Current `librarian parse --ocr` (Tesseract):** equations vanish completely on outlined copies and garble on raster (`\frac{x^{n+1}}{y}` -> `"girth | y"`, `\frac{x^{n}+1}{y}` -> `"a+ | y"`).
2. **Whole-page horizontal ink-bar geometry + Tesseract sub-crops:** pixel geometry survives completely (Setting 1 vs Setting 2 bar widths `108 px` vs `25 px`; `exp_plus_in` vs `exp_plus_out` `+` component vertical offset `-45.0 px` vs `-30.5 px`, 10× SNR), **but** Tesseract still fails on isolated italic math crops (`x^{n+1}` -> `'grt'`, `x` -> `'t'`).
3. **Whole-page white-clearance ink-bar localization (`24–69 ms/page`) + MIT `pix2text-mfr-1.5` ONNX (`strangelab/pix2text-mfr-1.5-onnx-cache`, MIT license, `119.8 MB` FP32 / `76.2 MB` FP16, ONNX Runtime CPU — same runtime Librarian already bundles):**
   - **12 / 12 exact** across original, outlined, and raster copies of both pairs (zero manual crops): distinguishes `\frac{x+1}{y}` vs `x+\frac{1}{y}` and `\frac{x^{n+1}}{y}` vs `\frac{x^{n}+1}{y}` on every copy.
   - Recovers EPA p. 2 vector-drawn `√` (`SD = \sqrt{\frac{\sum (X_i - \overline{X})^2}{(n-1)}}`) and NIST TN 1297 p. 15 Welch-Satterthwaite `(B-1)`.
   - Real 1987 NASA scan p. 67 (known crops): recovers `2.8 \times 10^{-5} / \mathrm{day}` (`O -> 0` on typewriter `OR`) and flags degraded typewriter exponents (`^{1/2}` flattened, `35.4 -> 35,4`) where human review remains required.
   - **Caution (corroboration finding):** on EPA p. 2, optical MFR misread `%D` as `\gamma_{oD}` and `%R` as `\mathcal{V}_0 R` where the native PDF text layer was exact. Optical MFR should **never** replace a healthy native text layer; it belongs strictly behind `Tier::Ocr` (outlined/raster pages) or explicit `FormulaDoubt` regions, corroborated against native text when present.
   - **Cost (8 GB M2 Mac budget):** `0 ms` / `0 MiB` on ordinary native pages (lazy load); `771 ms` cold load, `509 ms` median per formula on 4-thread Linux CPU (`~107 ms` reported on Apple Silicon), `337.2 MiB` peak RSS. Note: `Texlet` (21.6 MB) was rejected for shipping consideration because its license is `AGPL-3.0-only`.

### 7.6 Peer Branch Review and Credit

- **Root (`review/omx-operator-slots`, PR #138 -> `476a907`):** adopted directly into this branch (`14/28 -> 28/28` OMX operator slots) and implemented Root's review note distinguishing unavailable characters (`None`) from genuine CMEX10 slot zero (`Some('\0')`) in `b6d2fdb`.
- **Kepler (`origin/codex/kepler`, `parse/witness.rs`) & Brunel (`origin/brunel/table-structure`, `ocr/ruled/digits.rs`):** both demonstrate checking damaged/withheld readings against rendered ink and keeping original losses visible in complete-page inventories. Applying that discipline to our non-math audit exposed the unmapped `MathematicalPi` `µm -> mm` 1000× hazard in NIST 1997 and the EPA vector-`√` omission.
- **Gutenberg (`origin/gutenberg/raster-charts`):** answer-key-free adjudication and avoiding shared reader bias reinforce our rule above: native geometry and optical MFR have orthogonal failure modes and must not blindly inherit one another's errors.

### 7.7 Round 2 Benchmarks, Robustness, Cost, and Isolated `origin/main` Check

**`opendataloader-bench` (paired release builds, Linux x86_64; holdout aggregate-only):**

| Split | Base `71b0b25` | Round 1 `94ce435` | Round 2 `593e982` | Delta vs Base | Delta vs Round 1 |
| --- | --- | --- | --- | --- | --- |
| Development (100 odd docs) | `0.93686` | `0.93763` | **`0.93766`** | **`+0.00080`** (5 gains / 0 losses) | **`+0.00003`** (2 gains / 0 losses) |
| Holdout (100 even docs, aggregate only) | `0.89112` | `0.89146` | **`0.89156`** | **`+0.00044`** | **`+0.00010`** |
| All (200 docs) | `0.91399` | `0.91455` | **`0.91461`** | **`+0.00062`** | **`+0.00006`** |

Development document gains vs Round 1 (`94ce435`): `01030000000145` (`0.96472 -> 0.96713`, `+0.00242`, recovering `\frac{1}{\sqrt{w}}` and `\frac{5.6}{k}`), `01030000000035` (`0.95251 -> 0.95326`, `+0.00075`); **0 losses**.

**Paired release cost & robustness sweep (Linux x86_64, `-j 1`, 200 ODL PDFs + 41 extra PDFs = 241 files / 731 pages):**
- Wall time (200 ODL PDFs, `-j 1`): `7.00 s` (`35.00 ms/p`) at `71b0b25` -> `6.93 s` (`34.67 ms/p`) at `94ce435` -> **`6.76 s` (`33.81 ms/p`)** at `593e982`.
- Peak RSS (`-j 1`): `66.5 MiB` (`71b0b25`) -> `65.7 MiB` (`94ce435`) -> **`70.2 MiB`** (`593e982`, `+3.7 MiB`).
- Robustness sweep: **241 / 241 files, 731 / 731 pages, 0 crashes, 0 accounting failures**.
- Tests & lint: `cargo fmt --all -- --check` clean, `cargo clippy -p librarian-core -p librarian-native -p librarian-cli --all-targets -- -D warnings` zero warnings, `librarian-core` 65/65 passed, `librarian-native` 60/60 unit + 3/3 persistence passed.
- Isolated 3-way apply against latest `origin/main` (`7e26d25`): verified clean `git apply --3way` with zero conflict markers; `layout::math` (10/10), `export::edition::text` (3/3), and `parse::symbols` (2/2) all pass.

### 7.8 Updated Shortest Mac Check for Root (Apple M2 Mac mini, 8 GB)

```bash
git fetch origin champollion/mathematical-notation
git checkout --detach origin/champollion/mathematical-notation
cargo test -p librarian-core --lib layout::math
cargo test -p librarian-native --lib export::edition::text
cargo test -p librarian-native --lib parse::symbols
cargo build --bin librarian --release
python3 tools/bench/benchmark.py \
  --librarian ./target/release/librarian \
  --bench /path/to/opendataloader-bench \
  --out /tmp/champollion-r2-mac-check
```

Confirm on macOS arm64: `opendataloader-bench` reproduces dev `0.93766` / holdout `0.89156`, wall time and peak RSS stay within budget, `librarian studio transcript` on a sample arXiv PDF preserves `\underbrace` and scripts, and `librarian export ID --format txt` distinguishes `\frac{x^{n+1}}{y}` from `\frac{x^{n}+1}{y}` audibly.

