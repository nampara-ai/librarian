#!/usr/bin/env bash
# Usage: bash verify-local.sh /absolute/path/to/librarian /new/output/path
# Required variables: PDFIUM, PB_DATA, PB_PYTHON, OD_BENCH, OD_PYTHON.
# Each input path must be absolute. The output folder must be new.
set -euo pipefail
: "${PDFIUM:?Set PDFIUM to libpdfium}" "${OD_BENCH:?Set OD_BENCH to the OpenDataLoader benchmark checkout}" "${PB_DATA:?Set PB_DATA to the ParseBench dataset}"
: "${OD_PYTHON:?Set OD_PYTHON to a Python installation with the repository scoring dependencies}" "${PB_PYTHON:?Set PB_PYTHON to the Python installation with parse-bench}"
repo="${1:?supply a working tree}"
out="${2:?supply a new output folder}"
[[ "$repo" = /* && "$out" = /* && "$PDFIUM" = /* && "$OD_BENCH" = /* && "$PB_DATA" = /* && "$PB_PYTHON" = /* && "$OD_PYTHON" = /* ]]
mkdir "$out"
cd "$repo"
export CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_CODEGEN_UNITS=12 CARGO_PROFILE_RELEASE_OPT_LEVEL=2
export LLAMACLOUD_BENCH_LLM_NORMALIZATION=off HF_HUB_OFFLINE=1 OPENBLAS_NUM_THREADS=1 OMP_NUM_THREADS=1 BENCH_GRITS_PAIR_WORKERS=1 MKL_NUM_THREADS=1
export CARGO_TARGET_DIR="$out/target"
cargo build --locked --release -p librarian-cli --bin librarian
bin="$CARGO_TARGET_DIR/release/librarian"
# The repository benchmark driver accepts a binary path. This wrapper
# forwards all arguments and selects the same OCR policy on every page.
export LIBRARIAN_BIN="$bin"
cat > "$out/selective" <<'EOF'
#!/usr/bin/env bash
set -eu
exec "$LIBRARIAN_BIN" "$@" --ocr=selective
EOF
chmod +x "$out/selective"
for profile in fast selective; do
  testbin="$bin"
  if [[ "$profile" == selective ]]; then testbin="$out/selective"; fi
  "$OD_PYTHON" tools/bench/benchmark.py --librarian "$testbin" --pdfium "$PDFIUM" --bench "$OD_BENCH" --out "$out/dp-$profile"
  for half in dev hold; do
    "$PB_PYTHON" tools/bench/parsebench.py --librarian "$testbin" --pdfium "$PDFIUM" --group table --group text_formatting --group text_content --half "$half" --data "$PB_DATA" --out "$out/pb-$profile-$half"
  done
done
if [[ -n "${SWEEP:-}" ]]; then
  "$OD_PYTHON" tools/bench/sweep.py --librarian "$bin" --pdfium "$PDFIUM" --jobs 4 "$SWEEP"
fi
