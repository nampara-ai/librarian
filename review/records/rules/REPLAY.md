# Reproduce the native PDF comparison

Use private scratch directories outside the checkout. Keep source files, rendered pages, extracted text, word coordinates, article-level results, and per-document logs there. The repository contains the evaluation code, corpus pins and aggregate results. The [plan](PLAN.md) precedes the parser changes. The [test package](https://github.com/nampara-ai/librarian/commit/d01f02244eb4a5eee783e6e9c932cfc4fd2eea20) records the independent evaluation methods.

## Builds

* PREVIOUS is the [prior integration](https://github.com/nampara-ai/librarian/commit/894abf5e617a8dfbba9c434337e6d529f214159d) published with results at 42f45c2.
* BEFORE is the [combined baseline](https://github.com/nampara-ai/librarian/commit/b102c50b6173fb50aba2f8d4935c11b5453d38bd), including Root through 9c409af.
* FIRST is the [initial parser change](https://github.com/nampara-ai/librarian/commit/0adb5c4dcd8d75c60863c7239e081daab669fdd4).
* AFTER is the [guarded parser](https://github.com/nampara-ai/librarian/commit/d1bbdc9e8d392a05b7deed305ebca50c1103db3b).

Build separate clean checkouts with Rust 1.96.0. Set PREVIOUS, BEFORE, FIRST and AFTER to the absolute paths to the resulting executables. Use the same local PDFium library for all runs. Set PDFIUM and SO to that library, BENCH to the absolute tools/bench directory in the final checkout. Start with an empty library and the Fast configuration, with no OCR or model assets. The two primary arms are also named rootplus and candidate in the receipts. The [additional 54-page protocol](../../../tools/bench/record_segmented/PROTOCOL.md) names BEFORE, FIRST and AFTER as rootplus, candidate and guard respectively.

```bash
umask 077
export CARGO_PROFILE_RELEASE_LTO=false CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16 CARGO_PROFILE_RELEASE_OPT_LEVEL=2
cargo build --locked --release -p librarian-cli --bin librarian
cargo fmt --all --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace --no-fail-fast
python -m ruff check tools
```

## Independent tests

Follow the [Federal Reserve instructions](../../../tools/bench/record_reserve/frb_records.md) and [crossed designs protocol](../../../tools/bench/record_challenge/PROTOCOL.md) in separate scratch directories. For the initial run use PREVIOUS, BEFORE and FIRST. For the guarded replay use BEFORE and AFTER. The candidate key refers to FIRST under results/first and to AFTER under results. The baseline is always BEFORE. Keep the script and truth pins intact. The financial reports compare published tables in two formats. The synthetic test varies drawing commands while holding printed text and coordinates fixed. Publisher series and original designs are the independent comparison units. Report measurements from each protocol separately.

## Development controls and regression suites

Both new ParseBench arms use the combined baseline as their incremental comparison reference. Verify the initial and guarded Markdown fingerprints against each other across both parts.

Use the [previous replay procedure](../integration/REPLAY.md) for the generated grids, four public sources, panel controls and paired benchmarks. In a new directory containing the pinned source kerala.pdf, run the [printed table replay](../integration/kerala/replay.sh) with BEFORE, AFTER and PDFIUM as positional arguments. Its original assessment compares row and column numbers, both spans, string and header status simultaneously. A one-row displacement can therefore invalidate most of a table. Inspect separate subcounts for the source of a change.

Use the pinned scorer checkout 5e01991435a0a44d0c903a0efd57cceac7e8bd2b for both DP-Bench and ParseBench through the comparison harness. Run four alternating DP pairs with four jobs on logical CPUs 0 through 3, then parse the DP inputs once with words and run record_audit.py on that same layout set for both readers. Record audit counts concern internal integrity. Ground truth quality comes from the other tests.

The faster ParseBench replay uses the exact Markdown from the prior integration as a verified reference for BEFORE, then BEFORE for FIRST and AFTER. Every input is parsed on each new arm. The scorer checks the source, metric, software and Markdown fingerprints. For each changed page it evaluates both readings and adjusts the full reference total. For a clean-room reproduction without retained Markdown, the original replay instructions include a full score from scratch. Keep normalization off. Review development and reserved results separately even when the mean improves.

Use the same 1,530-file stress corpus with the original 60-second timeout and four jobs. The repeated panel and portability checks use the earlier locked inputs. The WebAssembly comparison passes the same layout JSON to both records readers. Browser rendering, OCR quality, and model choice lie outside this experiment.

## Repeated timing and warning scope

Repeat the DP-Bench timing procedure in a new directory with eight alternating pairs and the same two executables. Keep both sessions. The result files include per-run child CPU times, wall times and machine snapshots. Run the new [single-page neighbors protocol](../../../tools/bench/record_neighbors/PROTOCOL.md) with a private parent directory. It checks the two dispositions in the [frozen plan](NEIGHBORS.md). Review the aggregate release and hold counts with the first command below.

After both ordinary stress sweeps, replay the same PDFs with the second command. CORPUS is the root of the 1,530-file PDF collection. Files are ordered by content hash and paired back to back on one worker. Every other pair reverses program order. Four workers share the same four logical CPUs. Each input is read for its digest before the pair, so the first parse also benefits from a warm file cache. The output includes completion status, summed child CPU and elapsed time inside individual calls for all files, summed reported parse time on jointly successful files, and order strata. Summed times across four concurrent workers can exceed elapsed wall time. The first and second order groups contain different documents. No single run establishes an upper bound on future performance.

```bash
python -B "$BENCH/record_neighbors/compare.py" "$PRIVATE/run/report.json" "$PRIVATE/audit.json"
taskset -c 0-3 python -B "$BENCH/comparison/sweep_pair.py" \
    --before "$BEFORE" --after "$AFTER" --pdfium "$PDFIUM" --corpus "$CORPUS"
```
