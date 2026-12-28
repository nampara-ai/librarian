#!/usr/bin/env bash
# Replay a pair of compiled readers on previously prepared inputs.
# Run with bash run.sh GROUP BEFORE AFTER PREPARED OUTPUT
# GROUP is first, second, distance, long, bookend, grid, grid/reserve or aperture.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
group=$1
before=$2
after=$3
inputs=$4
output=$5
: "${LIB:?set LIB to a throwaway library}"
: "${PDFIUM:?set PDFIUM to the PDFium library}"
case "$group" in
    first)    flags=(); panels="$here" ;;
    second|distance|long|bookend|grid|grid/reserve|aperture) flags=("--$group"); panels="$here/$group" ;;
    *) exit 2 ;;
esac
mkdir -p "$output"
args=()
collect() {
    local name=$1 source=$2
    shift 2
    python3 -B "$here/measure.py" "$before" "$source" "$output/before/$name" "$@"
    python3 -B "$here/measure.py" "$after"  "$source" "$output/after/$name" "$@"
}
arm() {
    collect "$@"
    args+=("$1=$2")
}
arm original "$inputs/public/original"
arm altered "$inputs/public/altered"
if [[ "$group" == first || "$group" == second || "$group" == grid || "$group" == grid/reserve || "$group" == aperture ]]; then
    arm control "$inputs/control/original"
    arm full "$inputs/control/pdfs"
fi
if [[ "$group" == first ]]; then
    arm stress "$inputs/stress/pdfs"
    arm generated "$inputs/generated/pdfs"
    arm shifted "$inputs/generated/pdfs" --shifted
fi
python3 -B "$here/compare.py" "$output/before" "$output/after" "$output/scores" "${flags[@]}" "${args[@]}"
if [[ "$group" == second || "$group" == distance || "$group" == grid ]]; then
    collect generated "$inputs/generated/pdfs"
    # The independent grader resolves its source PDFs beside the script.
    mkdir "$output/grader"
    cp "$panels/generated/"{proof.json,truth.json,grade.py} "$output/grader/"
    ln -s "$(cd "$inputs/generated/pdfs" && pwd)" "$output/grader/pdfs"
    python3 -B "$output/grader/grade.py" "$output/before/generated" "$output/after/generated" "$output/scores/generated.json"
fi
