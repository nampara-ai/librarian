# Librarian fast-mode experiments

Private engineering handoff for Nampara. The two experimental Rust diffs include context from the private repository. Keep this archive private. The public benchmark PDFs, reference text, model files, and any user documents are excluded.

## What this work establishes

I tested two strategies on the 100 odd-numbered DP-Bench development pages. I used PyMuPDF's default find_tables as a stand-in for a native PDF table extractor and PDFium for visual evidence. Librarian's production code uses its own reconstruction logic. This environment has no Rust toolchain, no built Librarian executable and no local ParseBench corpus. These experiments measure the behavior of the prototype. They establish no change to Librarian's TEDS, MHS or ParseBench scores.

There were 17 pages containing 25 reference tables and 83 other pages. Every positive page contained at least 101 extracted words. The study cannot establish the OCR contribution on ParseBench. A page counts as a shape match if the entire sorted multiset of (rows, columns) matches the reference. The check ignores reading order and cell content. Separate checks cover changed cells.

| Method | Table pages flagged / 17 | Other pages flagged / 83 | All dimensions matched / 17 |
| --- | ---: | ---: | ---: |
| PyMuPDF default | 12 | 7 | 8 |
| 72 dpi raster rules alone | 8 | 17 | 4 |
| Native plus selective repair | 12 | 7 | 10 |

The two repair rules were developed after inspecting development failures. There is selection bias. No new detection wins and no extra non-reference pages flagged. The 100 even-numbered pages remain untouched. Neither reference answers nor filenames enter the repair functions.

The broad visual pass rendered 72 dpi grayscale and searched connected horizontal and vertical strokes. It found no positive pages the native pass missed. It also mistook illustration textures for grids. Median elapsed time for the Python render plus the grid search was about 4.4 ms per page, with p95 about 25.8 ms in the initial run, excluding opening, text extraction and scoring. The measurement uses the median of three calls per already-open page. Machine and cache effects matter. The scanner skips unusually large pages. No speedup claim follows from this timing.

The selective repair requested a render on 8 pages. The first rule tests a smaller grid when the native one has entirely empty tracks. It requires close agreement on the outside border, identical word membership, all tracks occupied and no interior rule that cuts through word interiors beyond tolerance. The second rule extends a one-row band of labels when consecutive lines of numbers fall under its columns. It stops on a large gap or incompatible prose.

Development case ending 089 went from 9 by 7 to 6 by 5. The rendered borders removed spurious cuts in a wrapped header. All 30 cells matched. Case 127 had three label strips. Extending their text columns yielded tables of 9 by 4, 5 by 5 and 5 by 5. All 86 cells matched. Together the four tables contain 102 nonempty cells and 14 blanks. The comparison normalizes whitespace. Both approaches can fail on other inputs. In particular a genuinely empty column can be intentional, and an aligned line of figures can belong to another field. Before production, reject a change that crosses known element ownership, captions, separate grids, figures or prose. Validate exact source word IDs, blank-cell positions, spans and row keys throughout the document.

A separate synthetic test writes 54 matched pairs of PDFs with the same native word positions, no vector paths, and a raster underlay. A vertical connection across a gap distinguishes the two alternatives. The proposal function correctly split all 54 separated cases and declined all 54 connected ones. The templates are deliberately simple and clean. This demonstrates that pixels add information for this constructed case. It does not measure real-world prevalence. The gate currently supports two vertically separated ruled regions. It cannot recognize the text of a scan.

## Source audit

Pinned Librarian commit e6cd05c26e87c7e02573f3e74d89f8f1deda55ad on claude/determined-tesla-dpbywq. This commit added the short-page visual check. See docs/PARSING_FOUNDATION.md sections 4.2, 7.1, 7.11, 7.12 and 7.15. The older held-out comparison in 7.11 predates the embedded trees of 7.12. The two sections use different parser builds.

In crates/librarian-core/src/layout, judge.rs embeds eight forests, finder.rs joins bands, tables/open.rs fits the column plan before stacked() searches for exact label repetitions. Split children inherit the original tracks. In reconstruct.rs the WIDER check (1.03) can discard an author's grid if a learned region contains additional words. Preserve both candidates when independent grids disagree with one predicted region. Use the existing table builder to refit both halves. Only let a split win if both sides have independently supported label bands and bodies, the cut crosses no word or spanning cell, and the sorted source IDs still agree. Keep the unsplit interpretation if the split fails. Treat a subtotal, detached heading, continuation and empty intentional column as adversarial controls. An earlier stage can already handle drawn lines, and tables/paint.rs already extends certain filled rows. First confirm which failures recur in actual Librarian output.

In tools/bench/score.py, heading_tree uses heading text and placement while discarding the count of hash marks. The TEDS path rewrites th as td. metric_check.py calls the pinned tree constructors and that exact normalization loop. It changed all 122 Markdown heading markers on 63 dev pages, and toggled the tags of 642 cells in 25 tables. The corresponding input trees were identical. Control changes to heading presence and cell content were visible. This observation concerns these two submetrics. The overall score can still move through the reading-order component, whose input is Markdown. The test examines the comparison structures without recomputing edit distance.

The ParseBench v1 table metric includes record matching. Formatting includes styles as well as titles. A useful control is a fixture with 1. Eligibility and 2. Appeals in 12 pt and 1.1 Coverage in 13 pt. Test known headings with and without declared bookmarks. outline.rs ranks size before label depth. A conservative fix would constrain child level only for a verified parent and sibling sequence, preserve explicit bookmarks, and refrain on dates and isolated decimals. Inspect relative title error and styling misses first.

## Reproduce the experiments

Use Python 3.12 in an isolated environment. Use trusted input PDFs. The scripts are research tools with native PDF dependencies. Keep production files in the parser's existing isolated worker system. PyMuPDF is used as an experimental comparator. No dependency is proposed for distribution with Librarian.

Obtain opendataloader-project/opendataloader-bench at 7af1d8f4d0c09f51ea1a5c6ba5f66e993286d109, with pdfs and ground-truth/markdown directories. Set OD to the checkout and LIB to the pinned Librarian checkout. Run from this folder with fresh output paths.

```sh
python -m pip install -r requirements.txt
python -m unittest discover -v
python pairs.py
python probe.py "$OD" --out repeat-vision.json
python compare.py "$OD" --out repeat-candidates.json
python check_cells.py "$OD" repeat-candidates.json
python metric_check.py "$LIB" "$OD"
```

development.json contains the first run. The 17 positive references came from the published eligibility list. The second run read every development Markdown file. All 100 per-page results agreed apart from timing. candidates.json contains the selective trial. PyMuPDF shape and cell extraction can vary by version. Eight Python tests passed, including a matched-report fixture and a missing-file refusal.

## Measure the gap on Librarian

Use a separate environment containing the project's parse-bench CLI, its evaluation dependencies, and pypdfium2. Pin the scorer version used by the original run, verify version and schema before comparison, and record the binary revision, model checksums, hardware, engine settings, wall time and failed inputs. The reference schema inspected for the harness comes from run-llama/ParseBench 565cf06b5c89250e128308a3c10a682da076f2ae. Use the v1 dataset. The test fixture exercised the report reader. The real four-run procedure is pending. The runner does not download models. Use an isolated workspace preconfigured with the relevant engines.

```sh
python ablate.py "$NEW_OUTPUT" --repo "$LIB" --librarian "$BINARY" --data "$PARSEBENCH_V1" --pdfium "$PDFIUM" --library "$TEST_LIBRARY"
```

The runner uses the repository's existing tools/bench/parsebench.py, with development documents only. It requests fast, OCR only, structure all only, and both. If these four v1 outputs already exist in directories fast, ocr, structure, both, use python ablate.py "$NEW_OUTPUT" --reports-only with a fresh paired report target. It compares identical example IDs and requires complete primary metrics, identical input case files, successful evaluations and matching Markdown files. It stops for missing outputs. Record, diagnose and report failures. Do not quietly remove them from the denominator.

The report breaks out content similarity, record matching, styling, titles, LaTeX and code. Count zero, sparse (1 to 79) and text-rich (80 or more) alphanumeric characters in the existing PDF text layer. That is a screening proxy. Invisible or corrupted text, figures and mixed pages require manual review on development data. Each metric uses examples that have the metric in all four arms. Read n before comparing. Weighted deltas for the primary metric show contributions to the overall change. For optional metrics a common denominator of all pages is used, so the weighted numbers are diagnostic. Interaction equals both minus OCR minus structure plus fast. The switches can also change routing and whether the embedded trees run. Interpret differences as pipeline effects. Check actual engine invocation counts from the run logs.

For a business-relevant gate, track the exact association of every critical row key, column path and amount. Check cold and warm throughput, p50 and p95, peak memory, false splits, lost text, nondeterminism and review volume. Develop on the development side. Freeze the variant, run document-paired holdout statistics once and use an additional untouched customer set for external claims. Report both wins and regressions.

## Experimental Rust diffs

projection.patch and partition.patch are separate review candidates anchored to e6cd05c. Both passed git apply --check against the fetched source. The Rust tests have not been compiled or run. Neither patch implements the Python raster experiment. No changes were pushed.

projection.patch preserves zero and partial headers in structural HTML, mixed emphasis inside header cells, and styling around inline code. The rendering change is observable by Markdown consumers. Check snapshots, all export paths, escaping and conversion through the v1 table converter. partition.patch checks source ID multisets around table assembly and tries the unsplit original when a split loses words. Measure sort and allocation overhead. Add a real repeated-last-label case before merging. A number of these improvements can affect product fidelity without moving a benchmark.

In a disposable worktree, evaluate each patch separately. Set LAB to this extracted folder.

```sh
git apply --check "$LAB/partition.patch"
git apply "$LAB/partition.patch"
cargo fmt --all
cargo test -p librarian-core
```

Repeat for projection.patch from a clean base. Compare unmodified and modified builds using identical inputs. Keep any revised Rust change separate from Claude's ongoing branch until test results justify integration.
