#!/usr/bin/env bash
# Drive the ordinary native parser and records executable on one independent panel.
set -euo pipefail
umask 077
[[ $# == 6 ]] || { echo "Usage: bash replay.sh {fresh|pages|replication|parallel|finalfresh|finalpages} SOURCE NEW_DIRECTORY PARSER PDFIUM RECORDS" >&2; exit 2; }
case "$1" in fresh|pages|replication|parallel|finalfresh|finalpages) ;; *) exit 2;; esac
here=$(cd -- "$(dirname -- "$0")" && pwd -P)
arb="$here/../forensic_arbiter"
study=$1
root=$2
dest=$3
mkdir -- "$dest"
fingerprint() {
    python -B - "$4" "$5" "$6" "$here" "$arb" <<'PY'
import hashlib,json,sys
from pathlib import Path
def sha(p):
    with open(p,'rb') as f:
        return hashlib.file_digest(f,'sha256').hexdigest()
tools=dict(zip(('parser','pdfium','records'),map(sha,sys.argv[1:4]),strict=True))
here,arb=map(Path,sys.argv[4:])
for path in [here/'score.py',here/'ledger.py',here/'spans.py',here/'annual_rows.py',here/'roll.py',arb/'run.py',arb/'certify.py']:
    tools[path.name]=sha(path)
print(json.dumps(tools,sort_keys=True))
PY
}
fingerprint "$@" > "$dest/start.json"
"$4" --library "$dest/library" parse "$root/pdfs" --words --plain --furniture --jobs 2 --pdfium "$5" --json --create-output -o "$dest/layouts" > "$dest/parse.log"
python -B "$arb/run.py" "$dest/layouts" "$root/pdfs" "$dest/arb" "$6" > "$dest/arb.json"
python -B "$arb/certify.py" "$dest/arb" "$dest/layouts" "$root/pdfs" > "$dest/arb/cert.json"
python -B "$here/ledger.py" "$dest/layouts" "$root/pdfs" "$dest/arb/checked" "$dest/result" > "$dest/assembled.json"
python -B "$here/score.py" "$study" "$root" "$dest/layouts" "$dest/result" > "$dest/scores.json"
fingerprint "$@" > "$dest/end.json"
cmp "$dest/start.json" "$dest/end.json"
mv "$dest/end.json" "$dest/complete.json"
