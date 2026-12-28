#!/usr/bin/env bash
# Start from the private inputs prepared by the selected study protocol.
# Run from any directory in the study's Python environment. NEW_PATH must be
# absent. Keep the entire directory private. A completed run has run.json.
set -euo pipefail
umask 077

usage() {
    echo "Usage: bash replay.sh {reserve|bank|treasury|canada|blind|confirmation|signs|signcheck|audit|safety} ROOT NEW_PATH EXE PDFIUM [PEER_BIN]" >&2
    exit 2
}

[[ $# == 5 || $# == 6 ]] || usage
bench=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd -P)
suite=$1
case "$suite" in
    reserve)      scorer="$bench/forensics/reserve.py" ;;
    bank)         scorer="$bench/forensics_banks/banks.py" ;;
    treasury)     scorer="$bench/forensics_transfer/score.py" ;;
    canada)       scorer="$bench/forensics_replication/score.py" ;;
    blind)        scorer="$bench/forensics_blind/score.py" ;;
    confirmation) scorer="$bench/forensics_confirmation/score.py" ;;
    signs)        scorer="$bench/forensics_signs/signs.py" ;;
    signcheck)    scorer="$bench/forensics_sign_check/score.py" ;;
    safety)       scorer="$bench/forensics_safety/score.py" ;;
    audit)        scorer="$bench/forensics_audit/score.py" ;;
    *) usage ;;
esac

absolute_path() {
    if [[ "$1" = /* ]]; then printf '%s\n' "$1"; else printf '%s/%s\n' "$PWD" "$1"; fi
}
for arg in "$@"; do [[ -n "$arg" ]] || usage; done
root=$(absolute_path "$2")
out=$(absolute_path "$3")
exe=$(absolute_path "$4")
pdfium=$(absolute_path "$5")
peer=$(absolute_path "${6:-$4}")
reader="$bench/forensics/reader.py"
if [[ ! -d "$root" || ! -x "$exe" || ! -x "$peer" || ! -f "$pdfium" || ! -f "$scorer" ]]; then
    echo "Check the input directory, executables, PDFium library and study scorer." >&2
    exit 2
fi
mkdir -- "$out"
pdfs="$root/pdfs"
case "$suite" in
    reserve) pdfs="$root/pages" ;;
    bank)
        pdfs="$out/pdf"
        mkdir -- "$pdfs"
        cp -- "$root/armenian-banks-2025.pdf" "$pdfs/"
        ;;
esac
[[ -d "$pdfs" ]] || { echo "Missing prepared PDF directory." >&2; exit 2; }

# Pin moving build products before parsing and confirm them after scoring.
identities() {
    python -B - "$suite" "$exe" "$peer" "$pdfium" "$reader" "$scorer" <<'PY'
import hashlib
import json
import sys

keys = ("parser", "declared", "pdfium", "reader", "scorer")
digests = {}
for k, name in zip(keys, sys.argv[2:], strict=True):
    with open(name, "rb") as f:
        digests[k] = hashlib.file_digest(f, "sha256").hexdigest()
print(json.dumps({"suite": sys.argv[1], "sha256": digests}, indent=2, sort_keys=True))
PY
}
identities > "$out/run.start"
layouts="$out/layouts"
"$exe" --library "$out/lib" parse "$pdfs" --plain --words --furniture --jobs 2 \
    --pdfium "$pdfium" --create-output -o "$layouts" --json > "$out/full.log"
python -B "$reader" "$layouts" "$pdfs" "$out/base" --declared "$peer" > "$out/base.json"
policy=()
case "${COMPLETE_PATHS:-0}" in
    0) ;;
    1) policy=(--complete-paths) ;;
    *) usage ;;
esac
python -B "$reader" "$layouts" "$pdfs" "$out/test" "${policy[@]}" > "$out/test.json"

case "$suite" in
    reserve)
        python -B "$scorer" "$root" "$out/base" "$out/test" > "$out/result.json"
        ;;
    treasury|canada)
        python -B "$scorer" "$root" --arm base "$layouts" "$out/base" \
            --arm candidate "$layouts" "$out/test" > "$out/result.json"
        ;;
    *)
        for arm in base test; do
            case "$suite" in
                bank) args=("$out/$arm/armenian-banks-2025.json") ;;
                signs) args=(--layouts "$layouts" --projection "$out/$arm") ;;
                *) args=("$layouts" "$out/$arm") ;;
            esac
            python -B "$scorer" "$root" "${args[@]}" > "$out/result-$arm.json"
        done
        ;;
esac
identities > "$out/run.end"
cmp "$out/run.start" "$out/run.end"
mv "$out/run.end" "$out/run.json"
printf '%s complete. Private reports in %s\n' "$suite" "$out"
