#!/usr/bin/env bash
# Parse unabridged, publisher-hashed reports using a new private output directory.
set -euo pipefail
umask 077
[[ $# == 5 ]] || { echo "usage: whole.sh STUDY PREPARED NEW PARSER PDFIUM" >&2; exit 2; }
dir=$(cd -- "$(dirname -- "$0")" && pwd -P)
mkdir -- "$3"
mkdir -- "$3/pdfs"
python -B - "$dir" "$1" "$2" "$3" <<'PY'
import json, hashlib, sys, shutil
from pathlib import Path
here, study, prepared, out = sys.argv[1:]
sources = json.loads((Path(here).parent/('instance_'+study)/'inputs.json').read_bytes())['sources']
for name, spec in sources.items():
    src = Path(prepared)/'raw'/spec.get('file',name+'.pdf')
    target = Path(out)/'pdfs'/(name+'.pdf')
    if not name.isalnum() or src.parent != Path(prepared)/'raw':
        raise ValueError('Invalid source')
    shutil.copyfile(src, target)
    if hashlib.sha256(target.read_bytes()).hexdigest()!=spec['sha256']:
        raise ValueError(name)
PY
sha256sum "$4" "$5" >"$3/binaries"
"$4" --library "$3/library" parse "$3/pdfs" --words --plain --furniture --jobs 2 --pdfium "$5" --json --create-output -o "$3/layouts" >"$3/parse.log"
sha256sum --quiet -c "$3/binaries"
