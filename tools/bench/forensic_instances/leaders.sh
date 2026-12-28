#!/usr/bin/env bash
# Run the independent leader experiment on a separately prepared panel.
set -euo pipefail
umask 077
[[ $# == 5 ]] || { echo "Usage: bash leaders.sh SOURCE NEW_DIRECTORY PARSER PDFIUM RECORDS" >&2; exit 2; }
here=$(cd -- "$(dirname -- "$0")" && pwd -P)
arb="$here/../forensic_arbiter"
mkdir -- "$2"
sha256sum "$3" "$4" "$5" "$here/leader_trial.py" "$here/leaders.py" > "$2/start.log"
"$3" --library "$2/library" parse "$1/pdfs" --words --plain --furniture --jobs 2 --pdfium "$4" --json --create-output -o "$2/layouts" > "$2/parse.log"
python -B "$arb/run.py" "$2/layouts" "$1/pdfs" "$2/arb" "$5" > "$2/arb.json"
python -B "$arb/certify.py" "$2/arb" "$2/layouts" "$1/pdfs" > "$2/arb/cert.json"
python -B "$here/ledger.py" "$2/layouts" "$1/pdfs" "$2/arb/checked" "$2/result" > "$2/assembled.json"
python -B "$here/leader_trial.py" "$1" "$2" "$here/../instance_leaders/inputs.json" > "$2/scores.json"
sha256sum --quiet -c "$2/start.log"
cp "$2/start.log" "$2/complete.log"
