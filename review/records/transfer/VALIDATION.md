# Release validation

The benchmark and controls ran on shared x86-64 Linux, Intel Xeon Platinum 8573C, nine available logical CPUs. The paired parser runs used a four-CPU affinity mask with four jobs, PDFium 8066 and one thread per math library. The timing comparisons below use the indicated masks and workloads. This is CPU-only lab evidence. Production Mac mini performance and memory pressure on smaller machines require separate measurement.

Use the [source map](README.md#freeze-history) and [machine-readable results](data/validation.json) for pins. Compile in clean checkouts with Rust 1.96.0 and wasm-bindgen 0.2.130 using the locked dependencies. For each binary copy the result before switching revisions. Use the same release settings for all four. The WebAssembly baseline is the prior [portable build](../PORTABLE.md) from `8c83614`, which has the same Rust sources as `4c75772`.

```bash
set -eu
umask 077
export CARGO_PROFILE_RELEASE_LTO=false
export CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16
export CARGO_PROFILE_RELEASE_OPT_LEVEL=2
cargo build --locked --release -p librarian-cli --bin librarian
cargo build --locked --release --target wasm32-unknown-unknown -p librarian-wasm
wasm-bindgen --target nodejs --out-dir wasm target/wasm32-unknown-unknown/release/librarian_wasm.wasm
```

With dependencies already present, local verification included cargo fmt, Clippy with all targets and warnings denied, and the entire workspace suite. F passed 135 tests with zero failures and zero ignored. The Python checks used Ruff. Keep the benchmark scripts from the final revision on the module path.

```bash
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0
cargo fmt --all --check
cargo clippy --offline --locked --workspace --all-targets -- -D warnings
cargo test --offline --locked --workspace --no-fail-fast
python3 -m ruff check tools/bench/record*.py
```

## Scoring boundaries

In the commands below BASE refers to the previous reader `8c83614`, D to the version before the rule-order change, E to the final reserved HTML experiment and F to the merged-corner revision. Each in-process timing is separate from document parsing. Output equality refers to the specified aggregate or file comparison. It does not establish semantic correctness of all content.

The HTML [release E data](data/release-e.json) match the isolated E results, excluding binary identifiers. The metadata-removal test was repeated using the E release reader. For F, replay all [pair, downstream and whole-file checks](FILINGS.md) with BASE and F on the saved layouts. Use the same source digest locks, workbook plan and peer version. Run [the workbook command](WORKBOOKS.md#repeat) on E and F. The controls use optimized F as the parser on the newly generated examples. Keep the E and F binaries separate.

## PDF controls

Use the [pinned preparation and evaluator](../DP.md#reproduce) in a private directory, including the specified Python environment, the thread limits and the synthetic robustness corpus. Use B for that comparison directory and BENCH for the current tools/bench. The commands below use fresh output directories.

```bash
taskset -c 0-3 env/bin/python -B "$B/dp_pair.py" --repo "$REPO" \
  --library "$PWD/pair-lib" --pdfium "$PDFIUM" --before "$BASE" --after "$F" \
  --modes fast --pairs 4 --jobs 4 --out "$PWD/pair-results"
taskset -c 0-3 "$F" --library "$PWD/pair-lib" parse "$PWD/bench/pdfs" \
  --plain --furniture --words --jobs 4 --create-output --pdfium "$PDFIUM" \
  -o "$PWD/layouts" --json > parse.jsonl
for bin in "$BASE" "$F"
do
  taskset -c 0-3 env/bin/python -B "$BENCH/record_audit.py" --librarian "$bin" --dp "$PWD/bench/pdfs" "$PWD/layouts"
  taskset -c 0-3 python3 -B "$BENCH/sweep.py" --jobs 4 --timeout 60 --librarian "$bin" \
    --pdfium "$PDFIUM" --library "$PWD/lib-sweep-$(basename "$bin")" corpus
done
```

The comparator uses Nutrient's archived Markdown in OpenDataLoader's [pinned benchmark](https://github.com/opendataloader-project/opendataloader-bench/tree/7af1d8f4d0c09f51ea1a5c6ba5f66e993286d109). We ran the local evaluator over those outputs. The reference scores reproduce the archive. No Nutrient executable or service ran.

| Fast, all eligible documents | Overall (200) | Reading order (200) | Tables (42) | Headings (107) |
| --- | ---: | ---: | ---: | ---: |
| Archived Nutrient | 0.88507 | 0.92501 | 0.70805 | 0.81902 |
| Librarian baseline | 0.91399 | 0.93526 | 0.84116 | 0.87548 |
| Librarian F | 0.91399 | 0.93526 | 0.84116 | 0.87548 |

These comparisons concern the unchanged Fast output. The optional records step is outside this score. ParseBench, OCR model performance and production legal workloads are outside this trial.

The four paired Fast runs had a median 1.543 seconds on BASE and 1.340 on F per 200 documents. E had a separate run with medians 1.448 and 1.381. Markdown and layout excluding timing were byte-equivalent under the harness's canonical comparison. Routes changed on zero documents. Compilations and other checks ran concurrently, and the extraction code is unchanged. Interpret these times as observations on a shared machine. No causal estimate of a speed change follows.

The independent record audit verified all 200 layouts on each build, including 41 documents with 54 tables, 368 rows, 1,656 cells and 4,379 source word links. Proposals did change. Header links went from 263 to 264, emitted figures from 384 to 391 and flagged tables from 25 to 26. These counts provide integrity and coverage checks. They carry no labels for the correctness of those new figures.

## Portable and native measurements

Use Node 24.24.0 with wasm-bindgen 0.2.130, release settings above. Define W as the path to the generated librarian_wasm.js and GROUPS_DIR as the parent of the six `raw` folders under their group names. Use the workbook and PDF directories from [the workbook audit](WORKBOOKS.md#repeat), [the geometry experiment](BAND_TRANSFER.md#repeat), [earlier PDF tests](../PDF.md) and [sparse challenge](../CHALLENGE.md). For full CLI cost, WHOLE contains subdirectories with the six parsed whole-filing groups. Run the CPU cost commands with each WebAssembly build.

```bash
node "$BENCH/record_portable.cjs" "$F" "$W" "$GROUPS_DIR"/{fir,larch,spruce,thousand,retro,archive}/raw
node "$BENCH/record_portable.cjs" "$F" "$W" books/raw priorbooks/raw
CHECK_BANDS=1 node "$BENCH/record_portable.cjs" "$F" "$W" \
  "$BANDS"/{dev,sides,reserved,opens,guard,shift,balanced,public}/layouts \
  "$PDF"/{dev-guard,reserved-guard,controls-guard,bls-guard,sparse-layouts}
taskset -c 1 python3 "$BENCH/record_native_cost.py" "$BASE" "$F" "$WHOLE"/{fir,larch,spruce,thousand,retro,archive}/raw
taskset -c 1 node "$BENCH/record_cpu.cjs" "$W" "$GROUPS_DIR/spruce/raw"
CHECK_BANDS=1 taskset -c 1 node "$BENCH/record_cpu.cjs" "$W" "$BANDS"/{reserved,opens}/layouts
taskset -c 1 python3 "$BENCH/record_band_pressure.py" "$BANDS/dev" "$PRIVATE/new" "$D" "$F" --repeats 5
```

The portable check compares decoded CLI JSON against the complete portable operation for every input. It verifies the source cell arrays, exercises stale layout rejection at both interfaces and checks the additional band operation on PDF. Each CPU batch preloads requests and warms the module. Four alternating process pairs give seven timed traversals per process. Values below are medians of process medians. Native timing uses four alternating orders after warmup. It launches the CLI for each file with stdout discarded. Child CPU includes JSON decoding, projection and serialization. CLI wall times additionally include Python launch and wait overhead. Timing a new CLI process and timing an already loaded WebAssembly module answer different questions.

| Optional operation | Prior CPU ms | F CPU ms | Change |
| --- | ---: | ---: | ---: |
| Native CLI, 90 whole filings | 1,795.07 | 1,930.50 | +7.5% |
| Node and WebAssembly, 97 HTML regions | 78.60 | 78.93 | +0.4% |
| Node and WebAssembly, 117 PDF layouts with optional geometry | 83.12 | 84.76 | +2.0% |

Processing richer records has a measurable cost. The table reports the total time for each workload on this host. The whole-file CLI measurement includes 90 launches. The WebAssembly result includes JSON output decoding in Node. The module size changed from 2,488,490 to 2,587,892 bytes.

Across 2,282 layouts, native and portable readers agreed on 13,318 tables and 1,042,918 cells. The set included 1,820 HTML regions, 108 complete workbooks and 354 PDFs. Every stale-input check passed. These results exercise the portable API under Node. Mobile browsers and handsets require separate tests.

## Dense synthetic pages

[The independent optimization experiment](SPEED.md) isolated the rule-ordering change. This final five-pair run uses the complete optimized CLI at D and F. The 80-table inputs put 100,000 word and rule entries on one page. Each successful result must preserve all 13 links per copied table and the complete report must compare equal. The last input adds one background rule, crossing the eight million limit. Both readers refused that request with empty stdout and the expected error.

| Tables and background | D CPU ms | F CPU ms | Change |
| --- | ---: | ---: | ---: |
| 1 horizontal | 54.18 | 47.94 | -11.5% |
| 8 horizontal | 75.04 | 56.39 | -24.8% |
| 80 horizontal | 445.83 | 203.55 | -54.3% |
| 80 vertical | 483.02 | 206.64 | -57.2% |
| 80 horizontal over limit | 449.99 | 44.22 | -90.2% |

These measurements exercise a pathological case. The comparison includes unrelated changes in the final reader. Do not extrapolate the multipliers to ordinary document processing.

## Independent checks

The release comparisons for all six HTML groups, both raw and stricter downstream metrics and all six whole-file scores matched E at F. These checks compare counts, input locks, paired differences and error categories. Binary fingerprints and timings are expected to differ. All 108 workbook results, their address-sensitive audit and the four-format controls agreed between the isolated F projection and the optimized F executable.

Across the two runs of 1,530 robustness inputs the parser handled 1,472 files covering 3,099 pages and refused 58. The refusal breakdown in both was 32 protected, 23 damaged, two unknown PDFium failures and one incomplete annotation check. This exercise covers parser survival. It supplies no semantic labels.

The previous PDF development, reserve, BLS and corruption checks retained their aggregate JSON. On the earlier [sparse challenge](../CHALLENGE.md), the optional link count for the partially ruled cases rose from 8 correct to 41 of 41. The ordinary reader already covered all 41. On its primary group 374 of 374 links remained exact. Across the [seven geometry groups](BAND_TRANSFER.md), the optimized F release reproduced the paired results. The [independent relation counts](data/pdf-associations.json) and [printed placement check](data/public-placement.json) were unchanged from the later geometry audit. The [sign and type controls](PRESSURE.md) matched the fourth reader's results, including the three false arithmetic checks and three date proposals. The initial failed grid assertion remains documented.

The isolated F projection used for the workbook replay had SHA-256 `abb0b5c10b857c46c4f821e0d895db684691b0a7b763a807561a679047729fa6`.

The actual XLSX checks used the E binary for the common workbook parse and then applied the two readers. Generated cross-format controls used F for parsing. Source and layout hashes are checked at the projection boundary. Benchmark work uses public or synthetic input. The repository contains aggregate checks and repeat instructions. Raw input documents, client data, external models, third-party executables and case-level ledger outputs stay outside this branch.
