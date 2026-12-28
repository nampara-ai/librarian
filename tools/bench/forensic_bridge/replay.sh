#!/usr/bin/env bash
# One source set, one native parse, three independent projections.
set -euo pipefail
umask 077
[[ $# -eq 6 ]] || { echo "Usage: bash replay.sh STUDY INPUT NEW_DIRECTORY PARSER PDFIUM RECORDS" >&2; exit 2; }
bench=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd -P)
here="$bench/forensic_bridge"
study=$1
root=$2
dest=$3
exe=$4
pdfium=$5
records=$6
case "$study" in
    external|holdout|future|final|period|review|issuers|counter) scorer="$bench/forensic_$study/score.py" ;;
    blind|confirmation|safety|audit) scorer="$bench/forensics_$study/score.py" ;;
    signcheck) scorer="$bench/forensics_sign_check/score.py" ;;
    signs) scorer="$bench/forensics_signs/signs.py" ;;
    treasury) scorer="$bench/forensics_transfer/score.py" ;;
    canada) scorer="$bench/forensics_replication/score.py" ;;
    bank) scorer="$bench/forensics_banks/banks.py" ;;
    reserve) scorer="$bench/forensics/reserve.py" ;;
    *) echo "Unknown study" >&2; exit 2 ;;
esac
[[ -d "$root" && -x "$exe" && -f "$pdfium" && -x "$records" && -f "$scorer" ]]
mkdir -- "$dest"
pdfs="$root/pdfs"
case "$study" in
    reserve) pdfs="$root/pages" ;;
    bank)
        pdfs="$dest/pdf"
        mkdir "$pdfs"
        cp "$root/armenian-banks-2025.pdf" "$pdfs/"
        ;;
esac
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
python -B "$here/bridge.py" "$layouts" "$pdfs" "$out" "$records" > "$out.json"
case "$study" in
    reserve)
        python -B "$scorer" "$root" "$out/guarded" "$out/bridge" > "$out/paired.json"
        python -B "$scorer" "$root" "$out/peer" "$out/bridge" > "$out/reference.json" ;;
    treasury|canada|external|holdout|future|final|period|review|issuers)
        python -B "$scorer" "$root" --arm guarded "$layouts" "$out/guarded" --arm peer "$layouts" "$out/peer" --arm bridge "$layouts" "$out/bridge" > "$out/paired.json" ;;
    *)
        for arm in guarded peer bridge; do
            case "$study" in
                bank) args=("$out/$arm/armenian-banks-2025.json") ;;
                signs) args=(--layouts "$layouts" --projection "$out/$arm") ;;
                *) args=("$layouts" "$out/$arm") ;;
            esac
            python -B "$scorer" "$root" "${args[@]}" > "$out/$arm.json"
        done ;;
esac
python -B "$here/retention.py" "$out" > "$dest/retention.json"
identity > "$dest/end"
cmp "$dest/start" "$dest/end"
mv "$dest/end" "$dest/complete.json"
