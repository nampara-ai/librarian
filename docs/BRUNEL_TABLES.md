# Brunel | table structure

Branch `brunel/table-structure` starts at `2ea807bf05a6d0c0208e3a7b24ab53445be72c64`. The changes use Rust and existing positioned words. They add no model, runtime package, provider request or new parser option.

See [Reconstructing OCR rows](BRUNEL_OCR_ROWS.md) for the subsequent scan trials against `3d8ba78`.

## Evidence for a grouped row

Centered titles can describe a sparse row with empty neighbors. A unique partition among spanning hypotheses cannot rule that out. The new schedule reader and top-row repair now require one independent sign of grouping. The center of at least one title must lie in the gap between two child labels with half a type size of clearance, or the same sequence of child names must repeat under another title. The existing checks still apply to every group.

A stricter trial demanded this evidence for each group. It eliminated 24 lost links on 42 OCR copies. It also cut exact tables from 24 to 15 on 30 new native schedules, and from 22 to 13 on their OCR copies. Requiring one supported group in the row retained 23 and 20 respectively. The 30 schedules contained 15 genuine grouped headers and 15 sparse singleton designs. A separate set of 24 schedules was sealed for the final check. All other sets had contributed aggregate feedback by this stage.

The base remains `2ea807b`. A link requires the body text, row label and full column heading path at a fixed address. The answer key supplies the number of heading rows. Count these as within-set comparisons on generated layouts. Collections and their raster copies share designs. The trials do not estimate population accuracy.

| Collection | Pages | Exact at base | Exact now | Links at base | Links now | Targets |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Horizontal layouts and controls | 42 | 15 | 17 | 628 | 650 | 1,125 |
| Portrait and landscape | 48 | 17 | 21 | 1,158 | 1,236 | 1,596 |
| Two-tier follow-up | 50 | 27 | 28 | 1,992 | 2,016 | 2,683 |
| Open and horizontal | 36 | 9 | 19 | 579 | 844 | 1,122 |
| Grouped and sparse titles | 30 | 12 | 23 | 951 | 1,378 | 1,635 |
| Sealed validation | 24 | 7 | 17 | 557 | 888 | 1,189 |
| **Native total** | 230 | 87 | 125 | 5,865 | 7,012 | 9,350 |
| OCR of horizontal layouts | 42 | 9 | 13 | 681 | 719 | 1,125 |
| OCR of grouped and sparse titles | 30 | 9 | 20 | 723 | 1,222 | 1,635 |
| OCR of sealed validation | 24 | 0 | 1 | 28 | 54 | 1,189 |
| **OCR total** | 96 | 18 | 34 | 1,432 | 1,995 | 3,949 |

Compared with the base, the six native sets gained 38 exact tables and 1,147 correct links. They recovered 85 spans and removed six incorrect spans. Two new wrong spans remained in the 36-page set. The three OCR sets gained 16 exact tables, 563 links and 38 spans. No previously correct exact table, span, link or nonblank address was lost against the base in these trials. The mixed controls retained 17 of 20 positive tables exactly and all six negative pages stayed clear. The government report tables matched the `221403a` readings. The sealed collection shows a large remaining OCR problem. Its 24 raster copies retained 54 of 1,189 links, with one exact table.

On the first two native sets the current reader recovered 38 of 90 tables exactly. The reference pipeline recovered 17. Thirteen exact tables were common to both. The model recovered four pages the current reader missed. A strategy selecting the better complete output on each page could reach at most 42 of 90 on this trial.

The lower sections retain the earlier numbers at `221403a` to show the cost of the additional check.

### Downstream check

The [records reader at 03562dc](https://github.com/nampara-ai/librarian/blob/03562dcf58d69a6403820e5cdea0d6e77c8712cb/crates/librarian-core/src/records.rs) made an independent choice of heading depth, row label and column path. I compiled the unmodified records module in a scratch driver and passed each full CLI output to `records::project`. For single-table results I required a projected first-column row label, a body row below the chosen header, the exact value at its address, and an ordered match of all nonempty heading names. The scorer collapsed whitespace and kept case. It supplied no labels to the records reader.

Across 230 native pages the reader matched 5,201 and 6,199 of 9,350 expected links with base and candidate respectively. Across 96 OCR copies the corresponding counts were 1,397 and 1,960 of 3,949. No earlier correct projection disappeared. The native projection added 7 off-target tuples and removed 924. The OCR projection added 1 and removed 415. An off-target tuple is an emitted address, label, path and value combination absent from the key. It may replace a different error at the same address. Check inferred spans and printed labels before accepting an association.

### Failure analysis and integration

The sealed 24 OCR pages contained 1,186 of 1,189 expected single-token numeric entries somewhere on the correct page. Just 65 entries were exact at the correct address. Of 17 pages with exactly one detected table, 16 had an incorrect row count and 12 had too few columns. To reproduce the token count, take nonblank body cells after column zero containing a digit and one whitespace-delimited token. Intersect their multiset with all whitespace-delimited tokens in the page's saved words, preserving multiplicity and case. This is a page-level overlap check. A match could come from another line. It assigns no credit for position. For the address count require one detected table and exact text at the same row and column.

The next trial should measure detection and row segmentation separately from recognition on new scans with known baselines. Keep an explicit count of values assigned to an incorrect row. Check that an improvement survives independent heading and row selection by the records reader.

In a temporary build I combined the current reader with `71b0b25` and replayed 439 pages through `relayout` with extraction fixed. Those pages comprised 230 native schedules, 96 OCR copies, 26 mixed controls and 87 public report pages. The combined build and this branch agreed on Markdown, cell text, dimensions and spans. The same comparison between `71b0b25` and the original base also matched. The final standalone debug executable was 135,503,248 bytes, up 208,616 bytes from the base with identical build settings. The product adds no runtime model.

### Finance integration note

A direct combination of `3bb6eca` and Finance's `8428fae` has one overlapping hunk in `from_table` in [reconstruct.rs](../crates/librarian-core/src/layout/reconstruct.rs). The printed group information comes from the table before title restoration. Pass that information to the body boundary check. Keep the painted row-label pass immediately after it and build the text rows from the resulting cells. In a temporary checkout the resolved section was

```rust
if !table.modelled {
    settle_body_boundary(&mut e, grouped);
    super::tables::grouped::painted_stubs(ctx, &mut e);
}
let mut rows: BTreeMap<u32, Vec<&str>> = BTreeMap::new();
for cell in &e.cells {
    rows.entry(cell.row).or_default().push(&cell.text);
}
```

The temporary combination passed all 85 core library tests with `cargo test --offline --locked -p librarian-core --lib`. The standalone Brunel branch passed all 57 core tests, formatting and Clippy with warnings denied. The combined check covers the two snapshots named above. The branches remain separate.

## What changed

* `9f46974` adds a reader for schedules with horizontal rules. Two rows with neighboring entries must support each divider. Different pairs may come from different rows. The reader intersects the whitespace intervals. An isolated amount must stay on the same side at both endpoints of every neighboring interval. Competing amounts for one label cause the reader to decline.
* `21b00ed` covers blank corners above row labels, repeated consecutive periods under different headings, and single-tier schedules with a rule for each record. An identifiable run of years requires repetition across groups. A plain amount can resemble a year.
* `221403a` repairs the top row of an existing grid with a complete second heading row. The first row can contain combined names or fragments of one name. Each title must select a unique contiguous run of two or more lower headings. The runs must exhaust the value columns. The repair skips model readings. The body boundary pass retains its previous evidence for grouping.

For a group heading centered at x and an admissible interval R for the right edge, the possible left edge lies in 2x − R with a tolerance of one type size. It must fit a supported gap. Work inward from the drawn right edge. Accept a unique partition within 4,096 attempted cuts. Other cases continue through existing reconstruction. See [tiers.rs](../crates/librarian-core/src/layout/tables/tiers.rs).

Root's `af6d684` also changes table reconstruction. Main incorporated it in `71b0b25`. Kepler independently [replayed the first two revisions](https://github.com/nampara-ai/librarian/blob/b5c703e68bad26688693a88785366caf71b875a9/review/transfer-20261227/digit-audit/groups/brunel/supplement.md). Those checks predate the top-row repair.

I also built main at `71b0b25` and a temporary tree with `221403a` applied to that revision. The existing `relayout` example replayed 331 pages with extraction fixed. Across the 202 private native pages, 42 OCR copies and 87 public report pages, the main replay matched the original base on Markdown, cell text and spans. The combined replay matched `221403a` on the same measures. No branch was merged.

## Earlier measurements at `221403a`

Independent agents generated new PDFs with separate answer keys. Each row below represents a distinct collection except for the OCR copies. The answer keys, generated PDFs and individual parse outputs stay outside Git. Earlier trial notes included digests of the synthetic keys. This revision omits them. Aggregate results from earlier collections guided subsequent research. The 36-page collection was generated for validation of that revision. The formal project benchmarks remain untouched.

An exact page requires one table with the right dimensions, all spanning-cell anchors and extents, and all cell text at the right addresses, including blanks. Whitespace collapses and case stays significant. Header flags, coordinates and reading order outside the table are unscored. A negative page requires zero tables. Nonblank counts give credit for exact text at the right address, including on an otherwise incorrect grid. A wrong table count yields zero such credit and an empty set of predicted spans for the paired comparison.

| Collection | PDFs | Exact at base | Exact at 221403a | Nonblank at base | Nonblank at 221403a | New wrong spans |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Horizontal layouts and controls | 42 | 15 | 17 | 1,196 | 1,198 | 1 |
| Portrait and landscape schedules | 48 | 17 | 22 | 2,303 | 2,311 | 0 |
| Two-tier follow-up | 50 | 27 | 28 | 3,359 | 3,361 | 0 |
| Final open and horizontal layouts | 36 | 9 | 20 | 1,412 | 1,428 | 2 |
| **Subtotal** | **176** | **68** | **87** | **8,270** | **8,298** | **3** |
| Mixed controls, including six negative pages | 26 | 23 | 23 | 725 | 725 | 0 |
| OCR copies of the first collection | 42 | 9 | 13 | 1,374 | 1,385 | 2 |

On the 176 native pages, 152 grids had the correct dimensions under both builds. The number with correct dimensions and spans rose from 70 to 88. Of 9,250 nonblank addresses, 28 gained correct text, all in headings. Across 292 expected spans the candidate recovered 33, introduced three wrong spans and removed two wrong spans. No previously correct exact table, span or nonblank address was lost. The three added errors occurred on pages already scored incorrect. An incorrect heading can associate a value with the wrong period. Review inferred groups before relying on them. Four of the 36 final pages still had the wrong table count.

With the top-row repair alone, 18 of 48 became 22 of 48 and 17 of 36 became 20 of 36. The new repair also introduced two of the three wrong spans. Comparing `21b00ed` with `221403a` preserved all serialized cells below row zero in the four collections, the mixed controls, the OCR copies and the government reports. All six negative controls stayed free of tables. The OCR copies used PyMuPDF grayscale at 216 dpi and Tesseract with `--dpi 216 --psm 6 pdf`. They test recovery from an embedded OCR layer. Their 1,639 nonblank targets repeat those of the first collection. Five spans were recovered, two new wrong spans appeared and no correct spans were lost.

The paired scorer also measures a body value together with its printed row label and complete path of column headings. On the 176 native pages, 4,357 of 6,526 such links were correct at base and 4,775 were correct at `221403a`. The 418 gains comprised 22, 92, 24 and 280 across the four sets. No links were lost. On the 42 OCR copies the count rose from 681 to 718 of 1,125. The 61 gains and 24 losses show a risk hidden by the page-level score. In particular, a new span can incorrectly extend a label to an adjacent period.

The engineering sets were separate from these trials. The first contained 72 documents with varied body bands, wrapping, alignment and sparsity. Exact matches rose from 13 to 64 by `9f46974`. In 36 further development cases the second revision improved 16 to 36. Development scores measure the designs used to build the reader.

### Public report checks

Four new public reports contained 87 pages, 99,477 words and 87 detected tables. Character and word accounting passed. The final revision changed the top row of four tables in the November 2026 BLS employment report. A visual check of PDF pages 16, 17, 18 and 27 confirmed the group names and the pairs of periods. The remaining three documents retained identical reconstructed document JSON and Markdown. These reports lack comprehensive answer keys.

Public sources for this check follow. Some agencies replace the current PDF at the same URL.

* [BLS employment, November 2026](https://www.bls.gov/news.release/pdf/empsit.pdf)
* [BLS CPI, November 2026](https://www.bls.gov/news.release/pdf/cpi.pdf)
* [Census residential sales, May 2026](https://www.census.gov/construction/nrs/pdf/newressales_202605.pdf)
* [Census residential sales, November 2026](https://www.census.gov/construction/nrs/pdf/newressales.pdf)

### Local cost check

The unoptimized Linux CLI with debug symbols disabled grew from 135,294,632 to 135,472,408 bytes. Five alternating single-worker parses of the 48-page collection after one warmup per build used median process CPU times of 6.39 and 6.09 seconds respectively. The observed ranges were 4.14 to 9.57 and 3.66 to 6.61 seconds on a shared host. The variation precludes a speed claim. Production size and throughput remain unmeasured.

## Table Transformer

[Microsoft's postprocessor](https://github.com/microsoft/table-transformer/blob/16d124f616109746b7785f03085100f1f6247575/src/postprocess.py) distinguishes row and column geometry from spanning cells. [aioaneid's training constraints](https://github.com/aioaneid/table-transformer/blob/11819eededba16c02378bbdcd8b27c9fee7b35d2/relax/relax_constraints.py#L294-L390) preserve token ownership as box edges move. Both ideas motivated the interval test. [Susanin1991](https://github.com/Susanin1991/table-transformer/blob/ebebb42e205c92d3def7619736443b2829cd9758/detr/util/cv2_prediction.py#L110-L133) uses OCR geometry and image operations. [baulbo](https://github.com/baulbo/table-transformer-simple-inference/blob/c233947e2902c2fea0fd97b8a3e28f6bb561feb2/main.py#L245-L301) uses row and column intersections with per-cell OCR. These are useful alternatives for scans. The private comparison used Microsoft's MIT postprocessor. All new parser code is original. Upstream code, DETR and weights stay outside this branch.

The comparison used the [Xenova FP32 export](https://huggingface.co/Xenova/table-transformer-structure-recognition/tree/5387550de655512721e1b88e4e42117001ba4813) of Microsoft's structure recognizer, 115,811,109 bytes. ONNX Runtime 1.24.4 ran on one CPU thread. PyMuPDF cropped the union of horizontal lines and rectangles at least 20% of page width and at most 2.5 points high, padded by 8 points, at 144 dpi. The export's normalization and 800/1000 edge settings applied. Each query used the softmax winner including the no-object class and a 0.5 cutoff. The reference `objects_to_cells` received native PyMuPDF words from the crop. Librarian used whole pages through PDFium. Cropping, word extraction and rendering differ. This measures two specific pipelines on these layouts. It does not establish general model rankings.

| Collection | TATR exact | Base exact | 221403a exact | TATR nonblank | 221403a nonblank |
| --- | ---: | ---: | ---: | ---: | ---: |
| Horizontal layouts and controls | 12/42 | 15/42 | 17/42 | 1,308/1,639 | 1,198/1,639 |
| Portrait and landscape | 5/48 | 17/48 | 22/48 | 914/2,341 | 2,311/2,341 |

TATR recovered the right grid shape on 32 of the first 42 pages. Librarian recovered 29. The model placed 298 nonblank entries correctly that Librarian missed on that set. Librarian placed 188 entries correctly that the model missed. Across the 90 PDFs, 13 exact tables were common to both, 26 were unique to Librarian and four were unique to the model. Even perfect selection between these complete outputs would reach 43 of 90 exact tables. The next experiment should measure whether a disputed grid can be resolved from independent image evidence, with a separate budget for false span assignments. A first trial can restrict the extra work to uncertain regions. Keep model inference optional and preserve a record of competing readings.

## Repeating the paired check

Use separate builds, fresh output directories, the same PDFium and identical PDF bytes. Supply an independent, privately held answer key. Python 3.12 with `blake3` is sufficient for the [comparison script](../tools/bench/table_pairs.py).

```sh
"$BEFORE" parse "$PDFS" --pdfium "$PDFIUM" -o "$LEFT" --words -j 2 --json
"$AFTER" parse "$PDFS" --pdfium "$PDFIUM" -o "$RIGHT" --words -j 2 --json
python3 tools/bench/table_pairs.py "$TRUTH" "$PDFS" "$LEFT" "$RIGHT"
```

Use one page per file. The JSON answer key is a list of records with PDF basename `file`, lowercase `sha256`, text matrix `rows`, and list `cells`. Give each span a zero-based `row` and `col` plus `rowspan` and `colspan`. Ordinary cells may be omitted from the list. Put the text at the upper left of a span and empty strings in all covered positions. Use empty arrays for both fields on a negative page. Optional `header_rows` enables the link measure. The scorer expands spans in the first column and specified heading rows, then checks each nonblank body entry at its address with the entire label path. It includes entries with a printed first-column label and at least one printed column heading. The reference supplies the heading depth to both readings. This measure tests the grid at that depth and leaves header classification unscored. The scorer verifies source hashes, rejects duplicate PDFs and checks word and character accounting. It prints aggregate JSON.
