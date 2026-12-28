#!/bin/sh
# Run in a prepared scratch tree (RUN.md). All programs use the staged local engines.
set -eu
V=$(cd "$(dirname "$0")" && pwd)
F=$(cd "$V/../font-mapping" && pwd)
: "${BEFORE:?absolute baseline executable}" "${AFTER:?absolute candidate executable}"
: "${LIB:?engine library root}" "${PDFIUM:?path to PDFium}"
export LIB PDFIUM OMP_NUM_THREADS=1 OPENBLAS_NUM_THREADS=1
case "${1:-expanded}" in
    initial) expected="$V/results"; cross=cross-before.json ;;
    expanded) expected="$V/results/expanded"; cross=cross-after.json ;;
    *) echo "select initial or expanded" >&2; exit 2 ;;
esac
mkdir baseline current audit results
python3 -B "$V/crossover/score.py" crosshold/corpus "$AFTER" "$PDFIUM" >"$cross"
cmp "$cross" "$V/results/$cross"
parse_group() {
    dest=$1
    executable=$2
    input=$3
    shift 3
    "$executable" --library "$LIB" parse "$input" -o "$dest" --create-output \
        --words --json --furniture --page-markers --jobs 1 --pdfium "$PDFIUM" "$@"
}

for group in typehold inkoriginal inkpartial inkfull pua_hold shifted_hold; do
    case "$group" in
        ink*) source="numreal/${group#ink}" ;;
        *) source="$group/corpus/pdfs" ;;
    esac
    parse_group "baseline/$group" "$BEFORE" "$source"
    parse_group "current/$group" "$AFTER" "$source"
    set --
    case "$group" in
        pua_hold) set -- --private-use ;;
        shifted_hold) set -- --shifted ;;
    esac
    python3 -B "$V/run.py" "$AFTER" "$source" "audit/$group" "$@"
done

python3 -B "$F/compare.py" baseline current typehold inkoriginal inkpartial inkfull pua_hold shifted_hold >results/default.json
python3 -B "$V/public/measure.py" numreal baseline audit >results/real.json
python3 -B "$V/public/outside.py" numreal audit >results/whole.json
python3 -B "$V/synthetic/score.py" typehold/corpus --layouts baseline/typehold --audit audit/typehold --after current/typehold >results/synthetic.json
python3 -B "$V/private/score.py" pua_hold/corpus --layouts baseline/pua_hold --audit audit/pua_hold >results/private.json
python3 -B "$V/shifted/score.py" shifted_hold/corpus --layouts baseline/shifted_hold --audit audit/shifted_hold >results/shifted.json

for group in cohort cohort-plus naturals; do
    set --
    case "$group" in
        cohort-plus) set -- --private-use ;;
        naturals) set -- --shifted ;;
    esac
    python3 -B "$V/run.py" "$AFTER" untouched/pdfs "audit/$group" "$@"
done
python3 -B "$V/run.py" "$AFTER" development/financial_tables audit/legacy
python3 -B "$V/run.py" "$AFTER" development/financial_tables audit/devshift --shifted
mkdir subset
python3 -B - "$V" <<'PYTHON'
import json
from pathlib import Path
import shutil
import sys

for row in json.loads((Path(sys.argv[1])/'subset/labels.json').read_bytes()):
    shutil.copyfile(Path('development/financial_tables')/(row['id']+'.pdf'),
                    Path('subset')/(row['id']+'.pdf'))
PYTHON
parse_group baseline/subset "$BEFORE" subset
python3 -B "$V/check_shifts.py" audit/legacy audit/devshift development/financial_tables baseline/subset >results/subset.json

private_audit() {
    "$AFTER" --library "$LIB" audit-digits --pdfium "$PDFIUM" --private-use "$@"
}
private_audit numreal/natural/r051.pdf >audit/dates.json
private_audit numreal/natural/r051.pdf --page 9 >audit/dates-nine.json
private_audit public/single/s050.pdf >audit/union.json
mkdir union
cp public/single/s050.pdf union/
parse_group baseline/union "$BEFORE" union --ocr=selective
python3 -B "$V/check_context.py" audit numreal/natural.json baseline/union/s050.layout.json >results/context.json
for file in results/*.json; do
    reference="$expected/${file##*/}"
    if [ "$file" = results/default.json ]; then reference="$V/$file"; fi
    cmp "$file" "$reference"
done
