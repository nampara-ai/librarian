#!/usr/bin/env bash
# Run with a fresh directory, the upstream llama-mtmd-cli binary, and Librarian's engines/vision directory.
# The training run used Python 3.12, ReportLab 4.4.10, PyMuPDF 1.26.6, llama.cpp b13726
# (Linux x86-64 CPU archive SHA256 3d9ca1807d3fa5f7d420995741bc728dc02cea6288ea0df34356f177b7e7ba2c).
# Set CPUS=4-7 on Linux to reproduce the affinity. Leave CPUS unset on other systems.
set -euo pipefail
if [[ $# != 3 ]]; then
    echo "usage: $0 OUT LLAMA_MTMD_CLI ENGINES_VISION_DIRECTORY" >&2
    exit 2
fi
out=$1
cli=$2
model=$3
if [[ -e "$out" || -L "$out" ]]; then
    echo "Choose a new output directory" >&2
    exit 2
fi
[[ -x "$cli" ]] || { echo "Missing llama-mtmd-cli" >&2; exit 2; }
here=$(cd -- "$(dirname "$0")" && pwd)
python3 - "$model" <<'PY'
import hashlib
import sys
from pathlib import Path

for f, digest in {
    "model.gguf": "660a8931ba33c8a604076f69b8785b36eadcdb1cc90004e9f89bf67615a0456d",
    "projector.gguf": "23f0d5dba9b7ef73f760e6870826e72d265a8938fdb975ed3b751853f496ac06",
}.items():
    with (Path(sys.argv[1]) / f).open("rb") as stream:
        if hashlib.file_digest(stream, "sha256").hexdigest() != digest:
            raise SystemExit(f"Unexpected LightOnOCR 3 file {f}")
PY
python3 "$here/teacher_ledgers.py" "$out"
for image in "$out"/train/???.png; do
    stem=${image%.png}
    # Shared CPU contention prompted a switch at 014. Reproduce the original
    # thread schedule since inference can vary slightly with CPU reductions.
    index=${stem##*/}
    threads=4
    affinity=${CPUS:-}
    if (( 10#$index >= 14 )); then
        threads=1
        affinity=${affinity%%[-,]*}
    fi
    cpu=()
    if [[ -n "$affinity" ]]; then cpu=(taskset -c "$affinity"); fi
    echo "Reading $image (threads=$threads)"
    "${cpu[@]}" "$cli" --model "$model/model.gguf" --mmproj "$model/projector.gguf" \
        --offline -ngl 0 --no-mmproj-offload --threads "$threads" --threads-batch "$threads" --ctx-size 12288 \
        --temp 0 --seed 0 --no-warmup --image "$image" -p grounding -n 900 \
        </dev/null >"$stem.pending" 2>"$stem.log"
    mv "$stem.pending" "$stem.txt"
done
