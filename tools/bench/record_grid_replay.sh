#!/usr/bin/env bash
# Run from a fresh private directory. Use absolute paths for the three inputs.
set -euo pipefail
umask 077
: "${BEFORE:?baseline binary}" "${AFTER:?candidate binary}" "${PDFIUM:?PDFium library}"
scripts="$(cd "$(dirname "$0")" && pwd)"
export PYTHONDONTWRITEBYTECODE=1
export OMP_NUM_THREADS=1 OPENBLAS_NUM_THREADS=1 MKL_NUM_THREADS=1
python "$scripts/record_grid_control.py" "$PWD/grid"
for side in before after; do
  cli="$BEFORE"
  if [[ $side == after ]]; then cli="$AFTER"; fi
  "$cli" --library "$PWD/lib-$side" parse "$PWD/grid/pdfs" \
    --plain --furniture --words --jobs 2 --create-output --pdfium "$PDFIUM" \
    -o "$PWD/grid/$side" --json >"grid/$side-parse.jsonl"
  python "$scripts/record_grid_control.py" "$PWD/grid" --layouts "$PWD/grid/$side" \
    --cli "$cli" >"grid/$side.json"
done
python "$scripts/record_grid_dates.py" "$PWD/dates" --first "$BEFORE" --second "$AFTER" \
  --pdfium "$PDFIUM" >dates.json
rustc --edition=2024 -A dead_code -O "$scripts/record_grid_calendar.rs" -o ./probe
python "$scripts/record_grid_calendar.py" | ./probe
