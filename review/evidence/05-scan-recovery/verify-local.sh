#!/usr/bin/env bash
# Run in a new directory with pinned dependencies and inputs. See checks/README.txt.
set -euo pipefail
: "${PDFIUM:?set PDFIUM}" "${OD_BENCH:?set OD_BENCH}" "${PB_DATA:?set PB_DATA}" "${OD_PYTHON:?set OD_PYTHON}" "${PB_PYTHON:?set PB_PYTHON}" "${PADDLE_LIBRARY:?set PADDLE_LIBRARY}"
repo="${1:?supply a Librarian checkout}"
out="${2:?supply a new output directory}"
for path in "$repo" "$out" "$PDFIUM" "$OD_BENCH" "$PB_DATA" "$PB_PYTHON" "$OD_PYTHON" "$PADDLE_LIBRARY"; do [[ "$path" = /* ]]; done
mkdir "$out"
cd "$repo"
export CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_CODEGEN_UNITS=12 CARGO_PROFILE_RELEASE_OPT_LEVEL=2
export LLAMACLOUD_BENCH_LLM_NORMALIZATION=off HF_HUB_OFFLINE=1 OPENBLAS_NUM_THREADS=1 OMP_NUM_THREADS=1 BENCH_GRITS_PAIR_WORKERS=1 MKL_NUM_THREADS=1 OMP_THREAD_LIMIT=1
export CARGO_TARGET_DIR="$out/target"
cargo build --locked --release -p librarian-cli --bin librarian
export LIBRARIAN_BIN="$CARGO_TARGET_DIR/release/librarian"
test -x "$LIBRARIAN_BIN"
test -d "$PADDLE_LIBRARY/engines/rec"
if [[ " ${PROFILES:-fast paddle multilingual} " == *" multilingual "* ]]; then
    command -v tesseract
    : "${TESSDATA_PREFIX:?point at tesseract data with osd and language packs}"
    export TESSDATA_PREFIX
fi
export LINK_MODE="${LINK_MODE:-labels}"
mkdir "$out/empty"
cat > "$out/run-profile" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
[[ "$1" == "--library" ]]
lib=$2
shift 2
case "$LINK_MODE" in
   labels) set -- "$@" --link-labels ;;
   rich) ;;
   *) exit 2 ;;
esac
case "$MODE" in
    fast) exec "$LIBRARIAN_BIN" --library "$lib" "$@" --jobs 4 ;;
    multilingual) exec "$LIBRARIAN_BIN" --library "$PADDLE_LIBRARY" "$@" --jobs 4 --ocr=multilingual ;;
    paddle) PATH="$EMPTY" exec "$LIBRARIAN_BIN" --library "$PADDLE_LIBRARY" "$@" --jobs 4 --ocr=selective ;;
    *) exit 2 ;;
esac
EOF
chmod +x "$out/run-profile"
export EMPTY="$out/empty"
ln -s /bin/bash "$EMPTY/bash"
for profile in ${PROFILES:-fast paddle multilingual}; do
  export MODE="$profile"
  "$OD_PYTHON" tools/bench/benchmark.py --librarian "$out/run-profile" --pdfium "$PDFIUM" --bench "$OD_BENCH" --out "$out/dp-$profile"
  for half in dev hold; do
    "$PB_PYTHON" tools/bench/parsebench.py --librarian "$out/run-profile" --pdfium "$PDFIUM" --group table --group text_formatting --group text_content --half "$half" --data "$PB_DATA" --out "$out/pb-$profile-$half"
  done
done
if [[ -n "${SWEEP:-}" ]]; then
  "$OD_PYTHON" tools/bench/sweep.py --librarian "$LIBRARIAN_BIN" --pdfium "$PDFIUM" --jobs 4 "$SWEEP"
fi
