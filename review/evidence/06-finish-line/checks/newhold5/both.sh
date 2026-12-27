#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"
export OPENBLAS_NUM_THREADS=1 MKL_NUM_THREADS=1 OMP_NUM_THREADS=1 OMP_THREAD_LIMIT=1 PYTHONDONTWRITEBYTECODE=1
case "$1" in
 baseline|candidate) ;;
 *) echo 'Specify baseline or candidate, followed by an absolute executable path.' >&2;exit 2;;
esac
for g in native bare rendered;do
 if [[ -e "$g-$1" ]];then echo 'Choose a scratch directory with fresh profile outputs.' >&2;exit 2;fi
done
for g in native bare;do python score.py "$g" "$1" "$2";done
python rendered.py "$1" "$2"
