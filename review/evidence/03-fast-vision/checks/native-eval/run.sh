#!/bin/bash
set -eu
here="$(cd "$(dirname "$0")" && pwd)"
: "${PDFIUM:?source env.sh first}"
export OMP_NUM_THREADS=1 OPENBLAS_NUM_THREADS=1 MKL_NUM_THREADS=1 RAYON_NUM_THREADS=2
exec "$here/../pbeval/venv/bin/python" "$here/compare.py" "$@"
