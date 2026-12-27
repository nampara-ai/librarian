#!/usr/bin/env bash
# Offline after inputs have been staged. The argument directories must be
# private scratch locations, outside the repository.
set -euo pipefail
if [[ $# != 6 ]]; then
    echo "usage: $0 TABLE_TEACHER PDFIUM LEDGERS EXHIBITS ICDAR NEW_OUTPUT_FOLDER" >&2
    exit 2
fi
binary=$1
pdfium=$2
ledgers=$3
exhibits=$4
icdar=$5
out=$6
here=$(cd -- "$(dirname "$0")" && pwd)
mkdir -m 700 "$out"
shopt -s nullglob
train=("$ledgers"/train/???.pdf)
if [[ ${#train[@]} != 24 ]]; then echo "Require all 24 training PDFs" >&2; exit 1; fi
"$binary" "$pdfium" "$ledgers/train" "${train[@]}" > "$out/training.jsonl"
export OPENBLAS_NUM_THREADS=1 OMP_NUM_THREADS=1
python3 "$here/table_student.py" fit "$out/training.jsonl" --truth "$ledgers/train" > "$out/student.json"
sha256sum "$out/student.json"
python3 "$here/placement_controls.py" "$binary" "$pdfium" "$ledgers/train" > "$out/placement.json"
for split in inventory exhibits practice competition; do
    case "$split" in
        inventory) src="$ledgers/validation"; truth=$src; count=16 ;;
        exhibits) src=$exhibits; truth=$src; count=48 ;;
        practice) src="$icdar/train/pages"; truth="$icdar/train/labels"; count=78 ;;
        competition) src="$icdar/evaluation/pages"; truth="$icdar/evaluation/labels"; count=128 ;;
    esac
    inputs=("$src"/*.pdf)
    if [[ ${#inputs[@]} != "$count" ]]; then echo "Incomplete $split" >&2; exit 1; fi
    "$binary" "$pdfium" - "${inputs[@]}" > "$out/$split.jsonl"
    python3 "$here/table_student.py" evaluate "$out/$split.jsonl" --truth "$truth" --model "$out/student.json" > "$out/$split.json"
done
