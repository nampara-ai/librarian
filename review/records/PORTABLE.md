# Portable projection checks

See [the experiment index](README.md) for scope. Source revision `8c83614` includes all four stages of the reader changes. Use a fresh, private scratch directory. Supply the paths to this checkout and a compatible native executable as `REPO` and `APP`. Use Rust 1.96.0, the locked dependencies, wasm-bindgen CLI 0.2.130 and Node 24.24.0. The runs used an optimized WebAssembly module and a debug native CLI with debug symbols off. These settings are for local measurements.

```sh
set -eu
umask 077
B="$REPO/tools/bench"
export CARGO_TARGET_DIR="$PWD/target"
export CARGO_PROFILE_RELEASE_LTO=false
export CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16
export CARGO_PROFILE_RELEASE_OPT_LEVEL=2
cargo build --manifest-path "$REPO/Cargo.toml" --locked --release \
    --target wasm32-unknown-unknown -p librarian-wasm
wasm-bindgen --target nodejs --out-dir wasm \
    "$CARGO_TARGET_DIR/wasm32-unknown-unknown/release/librarian_wasm.wasm"
W="$PWD/wasm/librarian_wasm.js"
```

## Projection cost

On shared Linux x86-64, Intel Xeon Platinum 8573C, we pinned the entire Node process to one logical CPU. No GPU. Preload the layout texts, serialize versioned requests once, then execute one full warm-up batch followed by seven timed batches. Each request includes the expected layout digest. The timed loop enters WebAssembly, decodes the request and layout, computes the projection, serializes the response, decodes it in JavaScript and counts the results. The process peak includes the Node runtime, loaded requests, warm-up and all trials. The measurements exclude original document parsing, OCR, model inference, disk reads, request construction and module loading.

The module had 2,488,490 bytes with SHA-256 `b9144c80200680068096904b7de7bea0aea121163510c0d4cf8495fe64ba1cf6`. The following counts describe workload size. Decimal candidates can include entries outside the independent reference set.

| Inputs | Layouts | Cells | Warm-up ms | Median batch ms | Median CPU ms | Peak KiB |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Apple and Oracle development excerpts | 47 | 4,158 | 152.52 | 60.60 | 60.37 | 65,492 |
| Ledger challenge and six boundary files with band checks | 36 | 1,636 | 160.45 | 51.67 | 51.68 | 66,456 |

The 36 layouts contain 34 detected tables. The reader emitted 382 spatial links, including eight on the extra boundary pages. The browser and the target Mac mini still require hardware measurements.

Use the parse directories with their original `librarian-parse.jsonl` receipts from [the filing run](EXTERNAL.md) and [the challenge](CHALLENGE.md).

```sh
taskset -c 1 node "$B/record_cpu.cjs" "$W" "$APPLE" "$ORACLE"
CHECK_BANDS=1 taskset -c 1 node "$B/record_cpu.cjs" "$W" "$SPARSE"
CHECK_BANDS=1 node "$B/record_portable.cjs" "$APP" "$W" "$APPLE" "$ORACLE" "$SPARSE"
```

## Native parity

The parity script checks decoded JSON equality, all original table cells including their coordinates and available word IDs, the optional band results, and stale-layout refusals. It compares the portable reader with a native child process per call. It emits aggregate counts. The ordinary projection and the original cells must remain identical when the optional check runs. A stale portable request appends a newline to valid JSON and keeps the old digest. A stale native request uses a wrong digest. These checks exercise integrity against a known receipt. They cannot authenticate a supplied receipt.

On the full local set the final CLI and WebAssembly responses agreed on all 172 layouts, covering 170 detected tables and 9,163 cells. The set combined 65 local development files, 24 Apple tables, 23 Oracle tables, 24 Waste Management tables and 36 challenge files. All 96 PDF layouts exercised the optional band check, with 85 tables supplying evidence. Both readers rejected all 172 stale input checks. An exact match across platforms tests consistency. Independent source comparisons measure correctness.

The cumulative native debug executable had SHA-256 `35d4e5522e7b76942558a503a2af3ba12d0b87869a185798312ed073288690aa`. Its reruns matched the original aggregate reports for the development and reserved synthetic PDFs, the BLS release, all eight source controls and the independent sparse challenge. The earlier sparse ledger aggregates matched as well. All six new core tests passed. Tests under the repository's Rust workflow command passed locally, with 61 in core, 56 in native and three in persistence. Four supplemental development reports validated against the generated JSON Schema, including a split heading and a displaced amount. Invalid invocations and requests for band evidence on HTML produced no partial JSON.

Formatting, workspace Clippy with warnings denied, Ruff on tools, and syntax checks of both Node scripts passed. Run this repository's tests and then the checks below from the checkout.

```sh
cargo test --locked -p librarian-core -p librarian-native --lib --test persistence
cargo fmt --all --check
cargo clippy --locked --workspace --all-targets -- -D warnings
ruff check tools
node --check tools/bench/record_cpu.cjs
node --check tools/bench/record_portable.cjs
```

## Earlier sparse ledgers

Use Python 3.12, ReportLab 4.4.10, blake3 1.0.12 and the original pinned generator. Supply the initial control executable and PDFium 8066 path as `BASE` and `PDFIUM`. The generator and scorer validate the input hashes.

```sh
git -C "$REPO" show 170a36888c69ea1ef6dc8d1dca236c129010d4ad:tools/bench/comparison/sparse_ledgers.py >ledger.py
python3 ledger.py cases
for run in before after
do
    bin="$BASE"
    if [ "$run" = after ]; then bin="$APP"; fi
    "$bin" --library "$PWD/lib-$run" parse cases/pdfs -o "$run" \
        --words --furniture --jobs 2 --create-output --json --pdfium "$PDFIUM" >"$run.jsonl"
done
python3 "$B/record_sparse.py" "$APP" cases before after
CHECK_BANDS=1 node "$B/record_portable.cjs" "$APP" "$W" after
```

All 48 pages preserved the normalized document, original page data and Markdown. The 12 fully ruled and 12 open-body cases each recovered 110 of 110 links without extras. The 12 shifted cases yielded 97 links with 13 unresolved amounts. The 12 missing-entry controls yielded 94 links. All 24 disrupted pages had disagreements and unpaired labels. The shifted and missing-entry controls have no per-record truth score. The separate [challenge](CHALLENGE.md) measures the accuracy of links and abstentions.

The exploratory development folder also contained five HTML controls and 12 additional locally generated PDF statements. They contribute to parity counts only. Reproduction using the supplied generators can omit these supplemental inputs. All numerical accuracy claims in the experiment index have their own pinned generators or source manifests.
