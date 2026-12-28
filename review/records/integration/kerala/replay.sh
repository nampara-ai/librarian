#!/bin/bash
# Starting in an empty scratch directory, supply just the downloaded kerala.pdf.
set -eu
umask 077
here=$(cd -- "$(dirname -- "$0")" && pwd)
if [ "$#" -ne 3 ]; then
    echo "Usage: bash replay.sh ROOTPLUS CANDIDATE LIBPDFIUM_SO" >&2
    exit 2
fi
baseline=$(realpath "$1")
candidate=$(realpath "$2")
pdfium=$(realpath "$3")
test -f kerala.pdf
for path in rootplus-lib candidate-lib rootplus-output candidate-output p38.pdf p38.labels.json replay-results.json; do
    if [ -e "$path" ]; then
        echo "Use a fresh scratch directory." >&2
        exit 2
    fi
done
python3 -B "$here/replay_printed_groups.py" prepare
sha256sum "$baseline" "$candidate" "$pdfium" > replay-binaries.sha256
expected=$(awk '$2 == "../../pdfium/lib/libpdfium.so" { print $1 }' "$here/original-lock.sha256")
test "$(sha256sum "$pdfium" | cut -d' ' -f1)" = "$expected"
export OMP_NUM_THREADS=1 OPENBLAS_NUM_THREADS=1 MKL_NUM_THREADS=1
for label in rootplus candidate; do
    binary="$baseline"
    if [ "$label" = candidate ]; then binary="$candidate"; fi
    HOME="$PWD" TMPDIR="$PWD" taskset -c 8 "$binary" --library "$PWD/$label-lib" parse "$PWD/p38.pdf" \
        --words --furniture --plain --jobs 1 --create-output --pdfium "$pdfium" \
        -o "$PWD/$label-output" --json > "$label-parse.jsonl" 2> "$label-stderr.txt"
done
sha256sum -c replay-binaries.sha256
python3 -B "$here/replay_printed_groups.py" report > replay-results.json
