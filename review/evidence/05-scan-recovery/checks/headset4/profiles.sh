#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")"
export OPENBLAS_NUM_THREADS=1 OMP_THREAD_LIMIT=1 OMP_NUM_THREADS=1 MKL_NUM_THREADS=1
: "${PDFIUM:?Specify the PDFium shared library path}"
group="$1"
if [[ "$group" != native && "$group" != searchable ]];then exit 2;fi
case "$2" in
  freeze) taskset -c 4,5 python evaluate.py "$group" freeze ;;
  candidate|baseline) taskset -c 4,5 python evaluate.py "$group" "$2" "$3" ;;
  *) exit 2 ;;
esac
