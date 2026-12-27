#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"
export OPENBLAS_NUM_THREADS=1 MKL_NUM_THREADS=1 OMP_NUM_THREADS=1 OMP_THREAD_LIMIT=1 PYTHONDONTWRITEBYTECODE=1
case "$1" in
  baseline|candidate) ;;
  *) echo "Expected baseline or candidate and an absolute binary path." >&2; exit 2;;
esac
for g in native bare; do
 if [ "$1" = baseline ]; then
   until [ -s "$g.json" ];do sleep 2;done
   python score.py "$g" freeze
 fi
 python score.py "$g" "$1" "$2"
done
