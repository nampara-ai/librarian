# Document Hierarchy, Passage Extents, and Cross-Reference Resolution

Date: 2026-12-28
Author: Linnaeus
Target machine class: Apple M2 Mac mini, 8 GB unified memory (measured on Linux x86-64; Mac verification noted in Section 5)

---

## 1. Branch, Revisions, and Commit Order

- **Branch:** `linnaeus/document-hierarchy`
- **Base revision:** `71b0b2568d5d292c76b8026f98da0b5fd7ca2b0c`
- **Code candidate revision:** `2519098252b70173b3217d3d51441056f966f866` (this report is committed immediately on top of it)
- **Latest `origin/main` checked for overlap:** `7e26d2538ba8b087c76b8026f98da0b5fd7ca2b0c`

Commit order (designed so Root can adopt or cherry-pick independently):

| Order | Commit | Scope |
| --- | --- | --- |
| 1 | `2fb201436649c5f914db9130fd1b529925761c98` | `crates/librarian-native/src/parse.rs`: Fix PDFium bookmark depth flattening via explicit pre-order traversal (`1..=16`). |
| 2 | `970ac9e704cf28ee85bcaeea873345e077d24d0d` | `crates/librarian-core/src/layout/{hierarchy.rs,references.rs,outline.rs,reconstruct.rs,render.rs}`, `crates/librarian-core/src/layout.rs`, `crates/librarian-native/src/office/build.rs`, `docs/PARSING_FOUNDATION.md`: Ordered-tree right-spine hierarchy solver, passage extents, uncertainty/alternatives, and scope-aware cross-reference resolution. |
| 3 | `2519098252b70173b3217d3d51441056f966f866` | `crates/librarian-core/src/studio/{outline.rs,mod.rs}`, `crates/librarian-core/src/editor.rs`, `docs/PDF_STUDIO.md`: Preserve calibrated born-digital heading levels in Studio, expose live `studio::hierarchy` and `studio::references`, and guard Editor section boundaries and `editor::path_at`. |
| 4 | HEAD | `review/linnaeus/README.md`: This report. |

---

## 2. Claim, Smallest Reproduction, and Expected Result

### Claim

1. **Bookmark extraction (`parse.rs`)**: `pdfium-render` 0.9.5's `PdfBookmark::parent()` drops the grandparent handle, capping the incumbent parent-walking loop at depth 2 and flattening every level 3–6 bookmark onto level 2. Walking `root()` / `first_child()` / `next_sibling()` in pre-order restores true bookmark depth (`1..=16`). On intact `rfc9110.pdf` (194 pages, 311 bookmarks), full ancestor-path accuracy rises from `0.093` to `0.997`; on sealed holdout `nist_sp800_53r5.pdf` (492 pages, 358 bookmarks), from `0.117` to `0.994`.
2. **Whole-document hierarchy, extents, and uncertainty (`layout::hierarchy`)**: Replacing the flat 8-tuple style ranker (`outline::grade`) with an ordered-tree right-spine candidate-parent solver fixes short ALL-CAPS sibling mis-nesting, unnumbered/counter inversions (`A. -> 1. -> a. -> (b)`), cover-line swallowing, 3-column margin misreads, split multi-line display titles, and attachment convention resets (`Appendix` / `Exhibit` / `Schedule`), while recording uncapped tree depth, governed element/page spans, primary decision provenance, and plausible `alternatives` when close parents compete. Exact native word and character accounting (`Stats::accounted() == true`) is preserved on every tested file (226 PDFs, 0 failures).
3. **Cross-reference resolution (`layout::references`)**: Resolves section, attachment, figure, table, same-page footnote, chapter-scoped endnote, and printed Roman/Arabic folio references against the reconstructed hierarchy, preserving conflicting candidates as `ambiguous` and reporting unresolved targets honestly as `missing`.
4. **Studio and Editor continuity (`studio`, `editor`)**: Born-digital Studio projection no longer overwrites calibrated parser levels with raw decimal depth, forces directory/opener rows to level 1, or promotes fallback paragraphs above existing chapters. `studio::hierarchy` and `studio::references` recompute live from visible editable blocks after manual edits; `editor::sections` no longer merges across a higher-level heading boundary.

### Smallest Reproduction (Unit Tests & CLI / Studio)

Run the targeted Rust unit tests (completes in `< 1 s`, offline, no PDFium required):

```sh
cargo test -p librarian-core -- \
  layout::hierarchy::tests \
  layout::references::tests \
  studio::hierarchy_tests \
  editor::tests::sections_respect_higher_heading_boundaries_and_path_at_tracks_edits
```

Expected result: all 8 targeted tests (and all 63 `librarian-core` / 56 `librarian-native` / 3 persistence tests) pass.

Smallest end-to-end PDF + Studio reproduction (using any multi-level PDF such as RFC 9110 or a 20-page policy PDF):

```sh
cargo build --release -p librarian-cli --bin librarian
./target/release/librarian parse input.pdf -o /tmp/out --pdfium /path/to/libpdfium --replace
./target/release/librarian rip input.pdf --output /tmp/out/input.librarian --ocr off --pdfium /path/to/libpdfium
```

Expected result:
- `/tmp/out/input.layout.json` contains `document.hierarchy.nodes` (with `parent_order`, `ancestor_orders`, `start_order..=end_order`, `start_page..=end_page`, `source`, `confidence`, and `uncertain`/`alternatives` where ambiguous) and `document.references` (`resolved` / `ambiguous` / `missing`).
- `document.stats` satisfies `unassigned_words == 0`, `duplicated_words == 0`, and `chars_in == chars_out + hyphens_removed`.
- `/tmp/out/input.librarian` opens directly in Librarian Studio with calibrated heading levels matching the parser (`blocks.json`).

---

## 3. Environment, Assets, Input Digests, and Scoring Method

- **Measured machine:** Linux `6.18.65-x86_64` (Ubuntu 24.04, glibc 2.39, 4 vCPU, x86-64).
- **Toolchain:** `rustc 1.96.0 (ac68faa20 2026-05-25)`, `cargo 1.96.0`.
- **PDFium:** Chromium PDFium build `8066` (`linux-x86_64`), `libpdfium.so` SHA-256 `7670b3c597b02dfa3f98b23b49c3bb52536312f1ea686b739321731b6011f5a9` (archive SHA-256 `0b43f405477cf2cfc4dbff06905093c3309756c6bca1fb9da99234a2ca97fed2`).
- **Benchmark repository:** `opendataloader-bench` commit `7af1d8f4d0c09f51ea1a5c6ba5f66e993286d109`, scored with unmodified `tools/bench/score.py` across all 200 PDFs (`odd` dev = 100, `even` holdout = 100).
- **Hierarchy scoring discipline:** Because flat heading similarity (`mhs`) ignores parent links, hierarchy accuracy is measured by matching reference and predicted headings strictly on `(page, y, normalized title)` — never using reference depth or parent — and reporting **both** denominators:
  - `Par(M)`: parent accuracy over matched headings.
  - `Par(F)`: parent accuracy over all eligible reference headings (penalizing missed headings).
  - `Path(F)`: exact full ancestor-path accuracy over all eligible reference headings.
  - `Rec`: heading title recall.
- **Holdout isolation:** Publisher families are separated cleanly across splits. Development used IRS (`irs_p17`, `irs_p334`), IETF (`rfc9110`), two unbookmarked commercial policies (`ca_fair_commercial_policy`, `ny_iso_cp1030`), and 5 manufactured controls. Sealed holdout held out whole unseen publisher families — NIST (`nist_sp800_63_3`, `nist_sp800_53r5`), Apress/ProGit (`progit`), FEMA/NFIP (`nfip_dwelling_policy`), PostgreSQL 17 (`postgresql_17`, 3,290 pages), plus unbookmarked US Courts/arXiv PDFs (`frcp_2024`, `scotus_loper_bright`, `arxiv_hrdoc`) — and was evaluated once on the frozen candidate without inspecting individual holdout errors during development.

### Input File SHA-256 Digests (External Corpora, Not Committed)

| Split | Document | Pages | Ref Headings | SHA-256 (prefix 16) |
| --- | --- | ---: | ---: | --- |
| Control | `01_insurance_twin_exclusions.pdf` | 20 | 19 | `73ab35edca8ba2ee` |
| Control | `02_short_caps_siblings.pdf` | 3 | 16 | `255a49629ad7fb4a` |
| Control | `03_legal_articles_and_leadins.pdf` | 4 | 21 | `2eea21151328bd09` |
| Control | `04_one_level_circular.pdf` | 2 | 6 | `d278cfd0d23ad5f9` |
| Control | `05_toc_and_appendix.pdf` | 5 | 9 | `5c0a62668acf3969` |
| Dev (intact / stripped) | `irs_p17.pdf` | 142 | 122 | `2d2381d62c7c77ed` / `5f433f017751486a` |
| Dev (intact / stripped) | `irs_p334.pdf` | 57 | 118 | `722639ba7bfd6f53` / `ceeee2ff24d03906` |
| Dev (intact / stripped) | `rfc9110.pdf` | 194 | 311 | `60b30efa10489008` / `71804b724ca22175` |
| Holdout (intact / stripped) | `nist_sp800_63_3.pdf` | 76 | 46 | `915bb812cb705918` / `5ce2bd342df09608` |
| Holdout (intact / stripped) | `nist_sp800_53r5.pdf` | 492 | 358 | `fc63bcd61715d018` / `7ddbd73fc649106e` |
| Holdout (intact / stripped) | `progit.pdf` | 501 | 123 | `4f133df8c89d4fda` / `670ebed2cdb8a998` |
| Holdout (intact / stripped) | `nfip_dwelling_policy.pdf` | 32 | 10 | `1a09f6d8c2b09d31` / `914ab3e3d06fd4e5` |
| Scale Holdout (intact / stripped) | `postgresql_17.pdf` | 3,290 | 3,983 | `8b4a641f1da23f00` / `060cd2ec8af6dfb1` |

---

## 4. Paired Outcomes, Adverse Cases, Cost, Trace, and Untested Territory

All paired runs compare release binaries of Base `71b0b256` vs Candidate `25190982`. Every run achieved `unassigned_words == 0`, `duplicated_words == 0`, and exact character accounting (`acct_fail = 0` across all 226 PDFs).

### 4.1 Manufactured Controls (Parser & Studio)

| Document | Route | Par(M) Base -> Cand | Par(F) Base -> Cand | Path(F) Base -> Cand | Heading Delta (Path) |
| --- | --- | --- | --- | --- | ---: |
| `01_insurance_twin_exclusions` | Parser | `1.000 -> 1.000` | `1.000 -> 1.000` | `1.000 -> 1.000` | `0` |
| `01_insurance_twin_exclusions` | Studio | `0.895 -> 1.000` | `0.895 -> 1.000` | `0.895 -> 1.000` | `+2 / 19` |
| `02_short_caps_siblings` | Parser | `0.750 -> 1.000` | `0.750 -> 1.000` | `0.500 -> 1.000` | `+8 / 16` |
| `02_short_caps_siblings` | Studio | `0.750 -> 1.000` | `0.750 -> 1.000` | `0.500 -> 1.000` | `+8 / 16` |
| `03_legal_articles_and_leadins` | Parser | `1.000 -> 1.000` | `1.000 -> 1.000` | `1.000 -> 1.000` | `0` |
| `03_legal_articles_and_leadins` | Studio | `1.000 -> 1.000` | `1.000 -> 1.000` | `1.000 -> 1.000` | `0` |
| `04_one_level_circular` | Parser | `1.000 -> 1.000` | `1.000 -> 1.000` | `1.000 -> 1.000` | `0` |
| `04_one_level_circular` | Studio | `1.000 -> 1.000` | `1.000 -> 1.000` | `1.000 -> 1.000` | `0` |
| `05_toc_and_appendix` | Parser | `1.000 -> 1.000` | `1.000 -> 1.000` | `1.000 -> 1.000` | `0` |
| `05_toc_and_appendix` | Studio | `0.333 -> 1.000` | `0.333 -> 1.000` | `0.000 -> 1.000` | `+9 / 9` |

Cross-references on controls: `10 / 10` exact across `01_insurance_twin_exclusions` (`Exhibit A, Section 1` -> p.20, `Section A.1` -> p.1, `Section B.1` -> p.6, `Section C` -> p.19, `Exhibit A` -> p.20, `Exhibit B` -> `missing`) and `05_toc_and_appendix` (`Appendix A` -> p.5, `Section 2.1` -> p.4, `Appendix A, Section A.1` -> p.5, `Table 1` -> `missing`).

### 4.2 Development Corpus (Intact & Bookmark-Stripped)

| Document | Mode | Route | Rec | Par(M) Base -> Cand | Par(F) Base -> Cand | Path(F) Base -> Cand | Path Count Delta |
| --- | --- | --- | --- | --- | --- | --- | ---: |
| `irs_p17` (142p, 122 refs) | Intact | Parser | `0.967 -> 0.967` | `0.237 -> 0.602` | `0.230 -> 0.582` | `0.230 -> 0.549` | `+39` (`28 -> 67`) |
| `irs_p17` | Intact | Studio | `0.967 -> 0.967` | `0.152 -> 0.491` | `0.147 -> 0.475` | `0.147 -> 0.443` | `+36` |
| `irs_p17` | Stripped | Parser | `0.926 -> 0.959` | `0.708 -> 0.966` | `0.656 -> 0.926` | `0.016 -> 0.861` | `+103` (`2 -> 105`) |
| `irs_p17` | Stripped | Studio | `0.943 -> 0.959` | `0.652 -> 0.829` | `0.615 -> 0.795` | `0.000 -> 0.730` | `+89` |
| `irs_p334` (57p, 118 refs) | Intact | Parser | `0.958 -> 0.992` | `0.434 -> 0.855` | `0.415 -> 0.848` | `0.415 -> 0.729` | `+37` (`49 -> 86`) |
| `irs_p334` | Intact | Studio | `0.958 -> 0.992` | `0.398 -> 0.838` | `0.381 -> 0.831` | `0.381 -> 0.712` | `+39` |
| `irs_p334` | Stripped | Parser | `0.958 -> 0.992` | `0.796 -> 0.974` | `0.763 -> 0.966` | `0.568 -> 0.958` | `+46` (`67 -> 113`) |
| `irs_p334` | Stripped | Studio | `0.958 -> 0.992` | `0.575 -> 0.923` | `0.551 -> 0.915` | `0.000 -> 0.907` | `+107` |
| `rfc9110` (194p, 311 refs) | Intact | Parser | `0.997 -> 0.997` | `0.093 -> 1.000` | `0.093 -> 0.997` | `0.093 -> 0.997` | `+281` (`29 -> 310`) |
| `rfc9110` | Intact | Studio | `0.994 -> 0.994` | `0.107 -> 0.987` | `0.106 -> 0.981` | `0.080 -> 0.955` | `+272` |
| `rfc9110` | Stripped | Parser | `0.997 -> 0.997` | `0.952 -> 0.990` | `0.949 -> 0.987` | `0.949 -> 0.987` | `+12` (`295 -> 307`) |
| `rfc9110` | Stripped | Studio | `0.994 -> 0.994` | `0.615 -> 0.987` | `0.611 -> 0.981` | `0.080 -> 0.955` | `+272` |

### 4.3 Sealed Holdout Corpus & 3,290-Page Scale Test (Unseen Publisher Families)

| Document | Mode | Route | Rec | Par(M) Base -> Cand | Par(F) Base -> Cand | Path(F) Base -> Cand | Path Count Delta |
| --- | --- | --- | --- | --- | --- | --- | ---: |
| `nist_sp800_63_3` (76p, 46 refs) | Intact | Parser | `1.000 -> 1.000` | `0.761 -> 0.978` | `0.761 -> 0.978` | `0.761 -> 0.978` | `+10` (`35 -> 45`) |
| `nist_sp800_63_3` | Intact | Studio | `1.000 -> 1.000` | `0.761 -> 0.978` | `0.761 -> 0.978` | `0.761 -> 0.978` | `+10` |
| `nist_sp800_63_3` | Stripped | Parser | `0.978 -> 0.978` | `0.200 -> 0.422` | `0.196 -> 0.413` | `0.022 -> 0.022` | `0` (`1 -> 1`) |
| `nist_sp800_63_3` | Stripped | Studio | `1.000 -> 1.000` | `0.283 -> 0.478` | `0.283 -> 0.478` | `0.065 -> 0.087` | `+1` |
| `nist_sp800_53r5` (492p, 358 refs) | Intact | Parser | `0.994 -> 0.994` | `0.118 -> 1.000` | `0.117 -> 0.994` | `0.117 -> 0.994` | `+314` (`42 -> 356`) |
| `nist_sp800_53r5` | Intact | Studio | `0.994 -> 0.994` | `0.118 -> 1.000` | `0.117 -> 0.994` | `0.117 -> 0.994` | `+314` |
| `nist_sp800_53r5` | Stripped | Parser | `0.994 -> 0.994` | `0.972 -> 0.907` | `0.967 -> 0.902` | `0.003 -> 0.902` | `+322` (`1 -> 323`) |
| `nist_sp800_53r5` | Stripped | Studio | `0.994 -> 0.994` | `0.885 -> 0.882` | `0.880 -> 0.877` | `0.003 -> 0.003` | `0` |
| `progit` (501p, 123 refs) | Intact | Parser | `1.000 -> 1.000` | `1.000 -> 1.000` | `1.000 -> 1.000` | `1.000 -> 1.000` | `0` (`123 -> 123`) |
| `progit` | Intact | Studio | `0.992 -> 0.992` | `1.000 -> 1.000` | `0.992 -> 0.992` | `0.992 -> 0.992` | `0` |
| `progit` | Stripped | Parser | `1.000 -> 1.000` | `0.829 -> 0.829` | `0.829 -> 0.829` | `0.008 -> 0.008` | `0` (`1 -> 1`) |
| `progit` | Stripped | Studio | `0.992 -> 0.992` | `0.762 -> 0.762` | `0.756 -> 0.756` | `0.016 -> 0.016` | `0` |
| `nfip_dwelling_policy` (32p, 10 refs) | Intact | Parser | `1.000 -> 1.000` | `1.000 -> 1.000` | `1.000 -> 1.000` | `1.000 -> 1.000` | `0` (`10 -> 10`) |
| `nfip_dwelling_policy` | Intact | Studio | `1.000 -> 1.000` | `1.000 -> 1.000` | `1.000 -> 1.000` | `1.000 -> 1.000` | `0` |
| `nfip_dwelling_policy` | Stripped | Parser | `1.000 -> 1.000` | `0.000 -> 0.100` | `0.000 -> 0.100` | `0.000 -> 0.100` | `+1` (`0 -> 1`) |
| `nfip_dwelling_policy` | Stripped | Studio | `0.500 -> 0.500` | `0.000 -> 0.000` | `0.000 -> 0.000` | `0.000 -> 0.000` | `0` |
| `postgresql_17` (3,290p, 3,983 refs) | Intact | Parser | `0.514 -> 0.514` | `0.026 -> 0.301` | `0.013 -> 0.155` | `0.013 -> 0.103` | `+359` (`53 -> 412`) |
| `postgresql_17` | Stripped | Parser | `0.517 -> 0.517` | `0.258 -> 0.274` | `0.133 -> 0.142` | `0.053 -> 0.077` | `+96` (`212 -> 308`) |

### 4.4 `opendataloader-bench` (200 PDFs, Unmodified `tools/bench/score.py`)

| Split | Run | Time | Acct Fail | Overall | NID | TEDS | MHS | MHS (struct) |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| ALL (200) | Base `71b0b256` | `2.02 s` | `0` | `0.9129` | `0.9342` | `0.8412` | `0.8749` | `0.9253` |
| ALL (200) | Candidate `25190982` | `2.28 s` | `0` | `0.9139` (`+0.0010`) | `0.9343` | `0.8412` | `0.8783` (`+0.0034`) | `0.9276` (`+0.0023`) |
| ODD (dev, 100) | Base `71b0b256` | — | `0` | `0.9363` | `0.9406` | `0.9819` | `0.9154` | `0.9568` |
| ODD (dev, 100) | Candidate `25190982` | — | `0` | `0.9364` (`+0.0001`) | `0.9408` | `0.9819` | `0.9154` | `0.9568` |
| EVEN (holdout, 100) | Base `71b0b256` | — | `0` | `0.8895` | `0.9278` | `0.7455` | `0.8168` | `0.8802` |
| EVEN (holdout, 100) | Candidate `25190982` | — | `0` | `0.8914` (`+0.0019`) | `0.9279` | `0.7455` | `0.8252` (`+0.0084`) | `0.8859` (`+0.0057`) |

### 4.5 Unbookmarked Real Documents (Robustness & Cross-Reference Sweep)

| Document | Pages | Acct | Time | Nodes (Max Depth) | Uncertain | Cross-Refs (`resolved / amb / missing`) |
| --- | ---: | --- | ---: | --- | ---: | --- |
| `ca_fair_commercial_policy.pdf` | 12 | `true` | `0.27 s` | `36 (D3)` | `4` | `14 (0 / 0 / 14)` |
| `ny_iso_cp1030.pdf` | 10 | `true` | `0.24 s` | `19 (D3)` | `2` | `11 (0 / 1 / 10)` |
| `frcp_2024.pdf` | 140 | `true` | `0.99 s` | `157 (D4)` | `13` | `563 (415 / 42 / 106)` |
| `scotus_loper_bright.pdf` | 114 | `true` | `0.65 s` | `67 (D3)` | `10` | `118 (36 / 0 / 82)` |
| `arxiv_hrdoc.pdf` | 16 | `true` | `0.35 s` | `21 (D3)` | `1` | `144 (15 / 0 / 129)` |

### 4.6 Standalone Wall Time and Peak Memory Cost (Linux x86-64)

Measured in isolated fresh child processes via `os.wait4` (`ru_maxrss`) to exclude Python harness memory:

| Document | Base Time / Peak RSS | Candidate Time / Peak RSS | Delta |
| --- | --- | --- | --- |
| `01_insurance_twin_exclusions.pdf` (20p) | `0.18 s` / `21.9 MB` | `0.18 s` / `22.2 MB` | `+0.00 s` / `+0.3 MB` |
| `irs_p17_stripped.pdf` (142p) | `6.63 s` / `97.7 MB` | `6.70 s` / `100.0 MB` | `+0.07 s` / `+2.3 MB` |
| `nist_sp800_53r5.pdf` (492p) | `5.95 s` / `135.6 MB` | `6.58 s` / `135.2 MB` | `+0.63 s` / `-0.4 MB` |
| `postgresql_17.pdf` (3,290p, 3,983 bookmarks) | `22.95 s` / `438.4 MB` | `25.27 s` / `444.5 MB` | `+2.32 s` / `+6.1 MB` |

### 4.7 Adverse Cases and Honest Remaining Limits

1. **`nist_sp800_53r5 (stripped)` local parent trade-off:** While full ancestor-path accuracy jumped from `0.003` to `0.902` (`+322` headings fixed after eliminating a cover-line swallow), immediate parent accuracy moved from `0.967` to `0.902` (`-23` headings) in parser, and Studio stripped `Path(F)` remained `0.003` because Studio's own non-heading promotion pass on stripped NIST still emits an early level-1 block.
2. **Unnumbered stripped manuals (`nist_sp800_63_3`, `progit`, `nfip_dwelling_policy`):** Without bookmarks, `progit (stripped)` (`Path(F) 0.008`) and `nist_sp800_63_3 (stripped)` (`Path(F) 0.022`) still suffer from an unmatched cover/front-matter heading capturing root, and `nfip_dwelling_policy (stripped)` (`0.100`) has uniform typography across sections with sparse explicit markers.
3. **`irs_p17 (intact)` lower than `irs_p17 (stripped)` (`0.582` vs `0.926`):** Some IRS bookmarks (`Chapter 1 Filing Information`) differ lexically from printed headings (`1. Filing Information`), leaving a mix of `Declared` and `Layout` headings across Part/Chapter boundaries.
4. **`postgresql_17.pdf` bookmark recall (`0.514`):** Nearly half of PostgreSQL's 3,983 bookmarks point to SQL command reference entries (`CREATE TABLE`, `ALTER INDEX`) that share body-like or inline-monospaced styling and are not promoted to `Role::Heading` by `outline::detect_headings`.
5. **External cross-references in policies (`ca_fair_commercial_policy`, `ny_iso_cp1030`):** Mentions pointing to external ISO forms or omitted subsections (`Section A.2`, `CP 00 10`) are honestly reported as `missing` (`14/14` and `10/11`), because those targets are absent from the single PDF.

### 4.8 End-to-End Clause Trace (Including Typographic Ambiguity)

**Concrete clause (`01_insurance_twin_exclusions.pdf`, page 6):**
- **PDF page 6:** Heading `B. EXCLUSIONS` -> subheading `1. Governmental Action` -> paragraph `"Seizure or destruction of commercial property by governmental authority is excluded. See Section A.1 above and Exhibit A, Section 1. ..."`
- **Parser (`layout.json`):**
  - `p6-e2` (`B. EXCLUSIONS`): `depth=2`, `parent_id="p1-e1"` (`COMMERCIAL PROPERTY`, `parent_distance_pages=5`), governed extent `order 33..=57`, `page 6..=10`, `source="sibling_sequence"`, `confidence=0.990`.
  - `p6-e3` (`1. Governmental Action`): `depth=3`, `parent_id="p6-e2"`, `ancestor_orders=[1, 33]`, governed extent `order 34..=35`, `page 6..=6`.
  - Twin `p17-e4` (`B. EXCLUSIONS` on page 17): `depth=2`, `parent_id="p15-e0"` (`PERSONAL PROPERTY`), governed extent `order 93..=105`, `page 17..=19`.
  - Cross-references from `p6-e4` (`governing_order=34`): `"Section A.1"` -> `resolved` to `p1-e3` (`COMMERCIAL PROPERTY > A. COVERAGE > 1. Covered Buildings`, `confidence=0.990`); `"Exhibit A, Section 1"` -> `resolved` to `p20-e1` (`EXHIBIT A — COMMERCIAL ENDORSEMENTS > 1. Ordinance or Law Endorsement`, `confidence=0.953`).
- **Markdown (`01_insurance_twin_exclusions.md`):** Line 59 `### B. EXCLUSIONS`, line 61 `#### 1. Governmental Action`, line 63 clause text.
- **Studio (`blocks.json`):** `p6-e2` (`heading`, `level=3`), `p6-e3` (`heading`, `level=4`), `p6-e4` (`paragraph`). `studio::hierarchy(&map)` projects the same parent links and extents live across edits.
- **Editor (`editor::sections` / `editor::path_at`):** Preserves full path `["COMMERCIAL PROPERTY", "B. EXCLUSIONS", "1. Governmental Action"]` and refuses to merge a trailing subsection across a higher-level heading boundary.

**Typographically ambiguous case (`ny_iso_cp1030.pdf`, page 6):**
- `p6-e2` (`"Loss Or Damage To Products"`): unnumbered heading indented on page 6 below `p6-e0` (`5. Additional Exclusion`) inside `p1-e5` (`B. Exclusions`).
- Emitted node: `parent_id="p6-e0"`, `source="indentation"`, `confidence=0.510`, `uncertain=true`, `alternatives=[{"parent_order": 5, "parent_id": "p1-e5", "score": 22.0, "reason": "indented under parent"}]`.

### 4.9 Untested Territory

- **Scanned / OCR-only multi-level books:** All paired hierarchy benchmarks above are born-digital PDFs; scanned multi-hundred-page books through `--ocr` or `--structure` were not benchmarked for hierarchy accuracy.
- **Office / EPUB / HTML inputs:** `office/build.rs` initializes the new `Document` fields cleanly and passes existing office tests, but DOCX/EPUB/HTML hierarchy accuracy was not separately benchmarked.
- **macOS arm64 (Apple M2 Mac mini, 8 GB):** All timings and peak RSS figures above were measured on Linux x86-64.

---

## 5. Conflicting Files, Dependencies, and Remaining Mac Check

- **New external dependencies:** None (zero `Cargo.toml` / `Cargo.lock` changes).
- **Files overlapping with `origin/main` (`7e26d2538ba8b087c76b8026f98da0b5fd7ca2b0c`) since base `71b0b256`:** Only 3 files out of 13 touched:
  1. `crates/librarian-core/src/layout.rs` (2 module exports + 2 optional fields on `Document`).
  2. `crates/librarian-native/src/parse.rs` (localized to `fn outline()`).
  3. `docs/PARSING_FOUNDATION.md` (Document JSON table + section 4.2 steps 11–12).
- **Shortest remaining Mac check (Apple M2 Mac mini, 8 GB):**
  1. Build release binary (`cargo build --release -p librarian-cli --bin librarian`) and run `cargo test --workspace`.
  2. Run `librarian parse` with macOS arm64 PDFium 8066 on one deep-bookmark PDF (`rfc9110.pdf` or `nist_sp800_53r5.pdf`) and one large book (`postgresql_17.pdf`), verifying peak memory (`footprint` / `/usr/bin/time -l`) stays well under 1 GB and `stats.unassigned_words == 0`.
  3. Open one `librarian rip` output (e.g., `01_insurance_twin_exclusions.librarian`) in Librarian Studio on macOS to confirm outline display and heading levels visually.

---

## 6. Disposition of Each Part

| Part | Commit | Recommendation | Rationale |
| --- | --- | --- | --- |
| PDFium pre-order bookmark traversal | `2fb20143` | **Adopt** | Self-contained 1-file bug fix; recovers `+0.877` to `+0.904` full-path accuracy on deep-bookmark specs (`rfc9110`, `nist_sp800_53r5`) with zero downside. |
| Ordered-tree hierarchy solver, extents & uncertainty | `970ac9e7` (`hierarchy.rs` + wiring) | **Adopt** | Large stripped-hierarchy gains (`irs_p17` `0.016 -> 0.861`, `irs_p334` `0.568 -> 0.958`, `nist_sp800_53r5` `0.003 -> 0.902`), improves `opendataloader-bench` on both odd (`+0.0001`) and even (`+0.0019`, `mhs +0.0084`) splits, `+6.1 MB` RSS on 3,290 pages, zero accounting failures. |
| Scope-aware cross-reference resolver | `970ac9e7` (`references.rs`) | **Adopt (read-only metadata)** | Optional `Document.references` field (omitted when empty); 10/10 on controls, 415/563 resolved on `frcp_2024`, honest `ambiguous`/`missing` reporting, no mutation of text or Markdown. |
| Studio born-digital level preservation, live `studio::hierarchy`/`references`, and Editor boundary/path guard | `25190982` | **Adopt** | Fixes Studio `Path(F)` collapses (`05_toc_and_appendix` `0.000 -> 1.000`, `rfc9110` `0.080 -> 0.955`, `irs_p334` `0.000 -> 0.907`, `irs_p17` `0.000 -> 0.730`) and keeps Editor section paths intact across splits/deletions. |
| Legacy `outline::grade` test helpers | `970ac9e7` (`outline.rs`) | **Hold (`#[cfg(test)]`) -> Retire later** | Kept gated under `#[cfg(test)]` solely to preserve existing `outline.rs` unit tests untouched; can be retired once those tests are migrated to `hierarchy::resolve`. |
