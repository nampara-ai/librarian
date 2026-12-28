#!/bin/sh
# Run outside the source tree with absolute paths and prepared inputs.
set -eu
: "${LIB:?}" "${PDFIUM:?}" "${BASE:?}" "${BIN:?}" "${FIRST:?}" "${FAKES:?}" "${CONTROL:?}"
E=$(cd "$(dirname "$0")" && pwd)
export PYTHONDONTWRITEBYTECODE=1
mkdir audits before after
labels=''
measure() {
    name=$1
    source=$2
    shifted=$3
    labels="$labels $name"
    for variant in before after; do
        binary=$BASE
        if [ "$variant" = after ]; then binary=$BIN; fi
        "$binary" --library "$LIB" parse "$source" -o "$variant/$name" --create-output \
            --words --json --furniture --page-markers --jobs 1 --pdfium "$PDFIUM"
    done
    python3 "$E/run.py" "$BIN" "$source" "audits/$name"
    if [ "$shifted" != - ]; then
        python3 "$E/run.py" "$BIN" "$source" "audits/$shifted" --shifted
    fi
}
measure signoriginal "$FIRST/original" -
measure signaltered "$FIRST/altered" -
measure signblind "$FAKES/pdfs" shifted
python3 "$E/run.py" "$BIN" "$CONTROL/pdfs" audits/control
python3 "$E/score.py" audits before "$FIRST" "$FAKES/pdfs" "$CONTROL/pdfs" scores
python3 "$E/untouched/inspect/inspect_control.py" "$E/untouched/manifest.json" \
    "$CONTROL/pdfs" audits/control > control_coverage.json
if [ -n "${NEXT:-}" ]; then
    measure neworiginal "$NEXT/original" -
    measure newaltered "$NEXT/altered" -
    measure newblind "${EXTRA:?}/pdfs" newshifted
    python3 "$E/score.py" audits before "$NEXT" "$EXTRA/pdfs" "$CONTROL/pdfs" next_scores --second
fi
if [ -n "${FINAL:-}" ]; then
    measure lastoriginal "$FINAL/original" -
    measure lastaltered "$FINAL/altered" -
    measure lastblind "${LAST:?}/pdfs" lastshifted
    python3 "$E/score.py" audits before "$FINAL" "$LAST/pdfs" "$CONTROL/pdfs" last_scores --third
fi
python3 "$E/../font-mapping/compare.py" before after $labels >parser.json
diagnose() {
    python3 "$E/bounds.py" audits "$@" >"$1/bounds.json"
    python3 "$E/bounds.py" audits "$@" --layouts before >"$1/automatic.json"
    python3 "$E/bounds.py" audits "$@" --layouts before --centers >"$1/centers.json"
}
diagnose scores "$FIRST" "$FAKES/pdfs" 1
if [ -n "${NEXT:-}" ]; then diagnose next_scores "$NEXT" "$EXTRA/pdfs" 2; fi
if [ -n "${FINAL:-}" ]; then diagnose last_scores "$FINAL" "$LAST/pdfs" 3; fi
