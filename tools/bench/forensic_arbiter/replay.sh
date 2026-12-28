#!/usr/bin/env bash
# One source set, one native parse, three independent projections.
set -euo pipefail
umask 077
[[ $# -eq 6 ]] || { echo "Usage: bash replay.sh STUDY INPUT NEW_DIRECTORY PARSER PDFIUM RECORDS" >&2; exit 2; }
bench=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd -P)
here="$bench/forensic_arbiter"
study=$1
root=$2
dest=$3
exe=$4
pdfium=$5
records=$6
case "$study" in
    fiscal|economic|hard|adverse|repeat|quarterly|interventions|temporal|beyond|lastmarks|close|locked|lockedgov) scorer="$bench/arb_$study/score.py" ;;
    external|holdout|future|final|period|review|issuers|counter) scorer="$bench/forensic_$study/score.py" ;;
    blind|confirmation|safety|audit) scorer="$bench/forensics_$study/score.py" ;;
    signcheck) scorer="$bench/forensics_sign_check/score.py" ;;
    treasury) scorer="$bench/forensics_transfer/score.py" ;;
    canada) scorer="$bench/forensics_replication/score.py" ;;
    *) echo "Unknown study" >&2; exit 2 ;;
esac
[[ -d "$root" && -x "$exe" && -f "$pdfium" && -x "$records" && -f "$scorer" ]]
mkdir -- "$dest"
pdfs="$root/pdfs"
identity() {
    python -B - "$exe" "$pdfium" "$records" "$scorer" <<'PY'
import hashlib, json, sys
def sha(path):
    with open(path,"rb") as f:
        return hashlib.file_digest(f,"sha256").hexdigest()
print(json.dumps(dict(zip(("parser","pdfium","records","scorer"),map(sha,sys.argv[1:]),strict=True)),sort_keys=True))
PY
}
identity >"$dest/start"
layouts="$dest/layouts"
out="$dest/$study"
"$exe" --library "$dest/library" parse "$pdfs" --words --plain --furniture --jobs 2 --pdfium "$pdfium" --json --create-output -o "$layouts" > "$dest/parse.log"
python -B "$here/run.py" "$layouts" "$pdfs" "$out" "$records" > "$out.json"
case "$study" in
    lastmarks|interventions|adverse|safety|audit|signcheck|blind|confirmation|counter)
        for arm in native finance decision; do
            python -B "$scorer" "$root" "$layouts" "$out/$arm" > "$out/$arm.json"
        done ;;
    *)
        arms=()
        for arm in finance native decision; do
            arms+=(--arm "$arm" "$layouts" "$out/$arm")
        done
        python -B "$scorer" "$root" "${arms[@]}" > "$out/paired.json" ;;
esac
case "$study" in
    locked|close|repeat|fiscal|hard|final|review|issuers|future)
        python -B "$here/company_pair.py" "$study" "$root" "$layouts" "$out" > "$out/transitions.json" ;;
    economic|quarterly|beyond|temporal|lockedgov)
        python -B "$bench/arb_$study/econ_pair.py" "$root" "${arms[@]}" > "$out/transitions.json" ;;
esac
# The decision is archived before row-level verification. The checked
# export is the final output. Keep its independent score alongside it.
python -B "$here/certify.py" "$out" "$layouts" "$pdfs" > "$out/cert.json"
case "$study" in
    lastmarks|interventions|adverse|safety|audit|signcheck|blind|confirmation|counter)
        python -B "$scorer" "$root" "$layouts" "$out/checked" > "$out/checked.json" ;;
    *)
        python -B "$scorer" "$root" --arm decision "$layouts" "$out/decision" --arm checked "$layouts" "$out/checked" > "$out/audited.json" ;;
esac
identity > "$dest/end"
cmp "$dest/start" "$dest/end"
mv "$dest/end" "$dest/complete.json"
