# Reproducing the CPU recheck

Use an empty private working directory on Linux and `umask 077`. All raw inputs, answers, logs and generated predictions stay outside Git. Set REPO to this checkout, B to `$REPO/tools/bench/comparison`, LIB to the isolated Librarian library, PDFIUM to `$LIB/engines/pdfium/lib/libpdfium.so`, CLI to the executable, and CPUS to up to four permitted logical CPUs. Use a separate output tree per build. The parser opens the files itself and emits its actual Markdown and layout. Avoid adding unrelated files to input or output folders.

## Verifying the recorded scripts

The measurements predate the Python lint cleanup. The original scripts are preserved at [5e01991](https://github.com/nampara-ai/librarian/tree/5e01991435a0a44d0c903a0efd57cceac7e8bd2b/tools/bench). Run the verification script from a checkout with that commit available locally. For checkouts without history, set `LIBRARIAN_MEASUREMENT_TREE` to the root of a separate local export of that commit. The verifier checks the maintained tools against a separate manifest and computes historical source digests from the original bytes. All recorded scores and script hashes remain intact. Use the frozen checkout to repeat the exact measurements. The maintained ICDAR preparer also requires `defusedxml`.

## Build and pin

Use Rust 1.96.0 and the committed lock file. Production code for this trial is at 7bd7995572cde60e1bf0f4c1037cf00cc99ed037. The first Standard trial used c64a876. The original control is 4e461c3. Use the current harness for all of them. See [the installation notes](../teacher-trial/REPRODUCE.md) for local assets. Install all of the pinned bundled script recognizers, layout, table detector, table encoder and decoder. Use PDFium 8066. No GPU, Tesseract or cloud service participates in the runs here.

```sh
export CARGO_PROFILE_RELEASE_LTO=false CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16
export CARGO_PROFILE_RELEASE_OPT_LEVEL=2 CARGO_PROFILE_RELEASE_INCREMENTAL=true
cargo build --release --locked --bin librarian
cargo fmt --all -- --check
cargo test -j2 --release --locked -p librarian-core --lib
cargo test -j1 --release --locked --config 'profile.release.package.librarian-native.opt-level=0' \
  --config 'profile.release.package.librarian-native.codegen-units=256' -p librarian-native --lib 'ocr::'
```

The compile overrides in the last command apply to the test package. The parser measurements use the release executable. Compilers and linker environments can change binary digests across machines. Verify each local run against the binary actually used.

## Concurrent staging and controls

Use Python 3.12, PyMuPDF 1.26.6, Pillow 13 with RAQM, ReportLab 4.4.10 and the fonts indicated by the generators. Use the CPU numbers available to the host. Each path below must be fresh.

```sh
taskset -c "$CPUS" python3 -B "$B/probe_ocr_concurrency.py" --binary "$CLI" --library "$LIB" > concurrency.json
for series in 0 1; do
  for task in 'scans structure' 'notices selective' 'native fast' 'native structure'; do
    set -- $task
    taskset -c "$CPUS" python3 -B "$B/filing_controls.py" --series "$series" \
      --group "$1" --mode "$2" --out "controls-$series-$1-$2" --jobs 1 --binary "$CLI" --library "$LIB"
  done
done
python3 -B "$B/script_switch.py" make mixed
python3 -B "$B/script_switch.py" make mixed-faded --faded
mkdir -p no-tools
for dir in mixed mixed-faded; do
  taskset -c "$CPUS" env PATH="$PWD/no-tools" OMP_NUM_THREADS=1 OPENBLAS_NUM_THREADS=1 \
    "$CLI" --library "$LIB" parse "$PWD/$dir/input" -o "$PWD/$dir/out" --create-output --words \
    --json --link-labels --furniture --jobs 1 --ocr=selective --pdfium "$PDFIUM" > "$dir/status.jsonl"
  python3 -B "$B/script_switch.py" score "$dir" "$dir/out"
done
```

Run [sparse_ledgers.py](../../tools/bench/comparison/sparse_ledgers.py) with the commands in its module header. Reuse the exact same generated inputs for both binaries. See the [public ledgers](../../tools/bench/comparison/PUBLIC_LEDGERS.md), [five-language test](../../tools/bench/comparison/TRANSFER.md) and [SoMark sample](../../tools/bench/comparison/SOMARK.md). Use one worker for independent external controls on a memory-constrained system. Check every JSON result for fresh input, a successful first attempt, no warning or fallback, the intended OCR route and complete exports. Report any exception. Check the aggregate control report digests before comparing.

## ParseBench v1

Follow [the pinned environment and input instructions](../teacher-trial/PARSEBENCH.md) in a dedicated scratch folder. Run the current scripts directly using absolute paths. Use the same interpreter for the published predictions, each profile and the ceiling diagnostic. Run `score_published.py` to populate the pinned cache and check original PDF identity. The paired run also verifies public Markdown hashes, IDs and rescored means. The command below is a sequential reproduction. Each run fully reparses the PDFs. Use separate parse and score invocations with `--step parse` and `--step score` to change worker counts for scoring. Our parse workers used three jobs for Fast and the two structure profiles and two for Selective. Scoring used four jobs, with three in the routing diagnostic. Reduce jobs on small machines. Running both parts concurrently increases peak memory.

```sh
PY="$PWD/.venv/bin/python"
"$PY" -B "$B/score_published.py" --repo "$REPO" --data data --cache public > agentic.json
run_profile() {
  local part=$1 mode=$2 jobs=$3
  shift 3
  taskset -c "$CPUS" "$PY" -B "$B/trial_parsebench.py" --repo "$REPO" --data data \
    --binary "$CLI" --library "$LIB" --pdfium "$PDFIUM" --jobs "$jobs" --part "$part" \
    --mode "$mode" --out "results/guard-$mode-$part" "$@"
}
for part in table text; do
  run_profile "$part" fast 3
  run_profile "$part" selective 2 --reference "results/guard-fast-$part" --cross-mode
  run_profile "$part" standard 3 --agentic public
  run_profile "$part" structure 3 --agentic public
  taskset -c "$CPUS" "$PY" -B "$B/routing_limit.py" --repo "$REPO" --data data \
    --part "$part" --prefix results/guard --jobs 3 > "limit-$part.json"
done
```

`structure` means Selective OCR plus all structure models. `standard` means Standard OCR plus all structure models. Each DWS pairing evaluates the public Markdown through the same adapter with the same normalization setting. Paired intervals use 10,000 source-group resamples and page-weighted scores. Similar file names determine grouping. Correlation can remain between groups. Shared pages and repeated measurements limit inferential claims. The separate routing diagnostic re-evaluates every distinct output for each case and checks the full, development and held scores. It deliberately uses the answer key to bound the gain possible by switching whole outputs. Its choices exist only in memory and may differ between categories for a shared input. Never count that result as a parser score.

## DP-Bench and file robustness

Use an empty scratch directory for DP-Bench. The preparer installs the pinned Python environment and evaluation data. Verify the separate PDFium copy matches the library.

```sh
bash "$B/prepare_dp.sh"
taskset -c "$CPUS" env/bin/python -B "$B/dp_pair.py" --repo "$REPO" --library "$LIB" \
  --after "$CLI" --modes fast --jobs 4 --out guard-fast
taskset -c "$CPUS" env/bin/python -B "$B/dp_standard.py" --repo "$REPO" --library "$LIB" \
  --after "$CLI" --modes all --jobs 3 --out guard-standard
python3 -B "$B/robustness.py" corpus
taskset -c "$CPUS" python3 -B "$REPO/tools/bench/sweep.py" --jobs 1 --librarian "$CLI" --pdfium "$PDFIUM" corpus
```

Keep the paired DP results for the complete set, the odd development split and the even reserved split. The pinned OpenDataLoader predictions and DWS Agentic submission are different comparators. The robustness sweep runs the native PDF parser. It checks crashes, refusals and accounting. It cannot certify OCR fidelity or verify semantic placement.

## Separate retry diagnostic

The CLI records attempt counts. A successful full retry can omit the underlying worker fault. To observe a new run, use a disposable instrumented checkout. The probe logs a category and process status at the existing worker recovery site. It publishes counts and a Markdown fingerprint. A separate retry on different scheduling cannot establish the cause of an earlier event. Keep this trace separate from the benchmark scores.

Run from the prepared DP scratch directory. Use the same Cargo profile overrides as above, a separate absolute CARGO_TARGET_DIR, and the production report as reference.

```sh
set -eu
mkdir diagrepo
git -C "$REPO" archive 7bd7995572cde60e1bf0f4c1037cf00cc99ed037 | tar -x -C diagrepo
env/bin/python -B "$B/retry_probe.py" instrument diagrepo
cargo build --manifest-path diagrepo/Cargo.toml -j1 --release --locked --bin librarian
taskset -c "$CPUS" env/bin/python -B "$B/retry_probe.py" run \
  --binary "$CARGO_TARGET_DIR/release/librarian" --pdfs "$PWD/bench/pdfs" --pdfium "$PDFIUM" \
  --library "$LIB" --reference guard-standard/report.json > retry.json
```
