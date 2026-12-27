#!/bin/bash
# Use absolute paths for binaries and existing local engines.
# Execute from dp_trial with fully built binaries in ../cook.
set -euo pipefail
base="${1:-../cook/base-cli}"
candidate="${2:-../cook/combined-cli}"
out="${3:-paired}"
jobs="${JOBS:-4}"
model_jobs="${MODEL_JOBS:-2}"
pairs="${PAIRS:-1}"
here=$(cd -- "$(dirname "$0")" && pwd)
runner=(taskset -c "${CPUS:-0-3}" env/bin/python -B "$here/dp_pair.py"
        --library "${LIBRARY:-../assets_trial/lib}" --repo "${REPO:-../repo}")
"${runner[@]}" --jobs "$jobs" --before "$base" --after "$candidate" --pairs "$pairs" --modes fast selective --out "$out"
"${runner[@]}" --jobs "$model_jobs" --after "$candidate" --modes all --out "$out-structure"
