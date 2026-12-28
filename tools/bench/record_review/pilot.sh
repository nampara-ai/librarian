#!/usr/bin/env bash
# Private paired replay for a second parser experiment. Use absolute paths.
set -eu
umask 077
if [ "$#" -ne 5 ]; then
    echo "Usage: bash pilot.sh PRIVATE_OUT GUARDED JOINT PDFIUM FRB_SAMPLE" >&2
    exit 2
fi
destination=$1
bench=$(cd "$(dirname "$0")/.." && pwd)
mkdir "$destination"
for study in neighbors schedules periods challenge segmented; do
    echo "$study"
    case "$study" in
        challenge|segmented) program=run ;;
        *) program=$study ;;
    esac
    run="$destination/$study"
    python -B "$bench/record_$study/$program.py" --work "$run" --pdfium "$4" \
        --arm "guarded=$2" --arm "joint=$3"
    if [ "$study" != segmented ]; then
        python -B "$bench/record_review/score.py" "$run" >"$destination/$study-geometry.json"
    fi
done
python -B "$bench/record_reserve/frb_records.py" "$5" --output "$destination/reserve" \
    --pdfium "$4" --engine guarded "$2" --engine joint "$3"
python -B "$bench/record_review/publisher.py" "$5" "$destination/reserve" \
    >"$destination/reserve-geometry.json"
