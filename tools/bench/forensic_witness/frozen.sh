#!/usr/bin/env bash
# Reuse the frozen loader, parser and Finance projection with a new registered manifest.
set -euo pipefail
umask 077
[[ $# == 5 ]] || { echo "usage: frozen.sh PREPARED NEW PARSER PDFIUM RECORDS" >&2;exit 2; }
here=$(cd -- "$(dirname -- "$0")" && pwd -P)
arb="$here/../forensic_arbiter"
src="$here/../forensic_instances"
mkdir -- "$2"
sha256sum "$3" "$4" "$5" "$src"/*.py "$arb"/*.py >"$2/start.log"
"$3" --library "$2/library" parse "$1/pdfs" --words --plain --furniture --jobs 2 --pdfium "$4" --json --create-output -o "$2/layouts" >"$2/parse.log"
python -B "$arb/run.py" "$2/layouts" "$1/pdfs" "$2/arb" "$5" >"$2/arb.json"
python -B "$arb/certify.py" "$2/arb" "$2/layouts" "$1/pdfs" >"$2/arb/cert.json"
python -B "$src/ledger.py" "$2/layouts" "$1/pdfs" "$2/arb/checked" "$2/result" >"$2/assembled.json"
sha256sum --quiet -c "$2/start.log"
cp "$2/start.log" "$2/complete.log"
