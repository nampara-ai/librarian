# Reproduce the 2021 transfer check

Use a fresh private work directory on Linux with Python 3.12.16, openpyxl 3.1.5, lxml 6.1.1, blake3 1.0.12, and Node v24.24.0. Set BENCH to the absolute path of tools/bench. Set SOURCE to the private directory with original SEC documents, FIRST and SECOND to the two absolute executable paths, PDFIUM to the shared library and TX to a clean local checkout of https://github.com/context-dot-dev/tablextract at 8e5d29663fef26ef8d7f3cb032656dd9105bdc09 with its dependencies. The peer verifier checks the commit, working tree and model.

```bash
set -eu
umask 077
S="$BENCH/record_external_2021.py"
python3 "$S" sources > sources.txt
```

Each line supplies a local filename, SHA-256 and EDGAR URL. Use cached originals when available. Follow SEC fair access rules for missing files. Keep the exact HTML and Financial_Report.xlsx bytes using the filenames given. The runner itself performs no downloads. Keep all files private except aggregate reports, hashes and public source locations.

```bash
python3 "$S" prepare --source "$SOURCE"
python3 "$S" parse --first "$FIRST" --pdfium "$PDFIUM"
python3 "$S" score --first "$FIRST" --second "$SECOND" --pdfium "$PDFIUM" --peer "$TX" > results.json
```

The selection and protocol were locked before downloading the 20 pairs. The reference and scorer pins preceded predictions. File hashes in prelock.sha256 refer to the selection and protocol. references.sha256 covers preparation.json, prelock.sha256 and the runner. scorers.sha256 lists the inherited scoring modules relative to tools/bench. The runner verifies raw source hashes, the HTML truth and extracted region digests, and a hash over every selected workbook coordinate, label, date, heading row and signed value. It checks the shared parser hash, source and layout receipts, and both reader hashes during scoring. The adjacent score file stores the binary pins.

The issuer check uses CIKs obtained from the EDGAR paths in the original, transfer, visible, fresh, scale, retro and archive HTML manifests. The corresponding modules are record_external.py and record_external_*.py. To repeat the intersection check, run the following from the same directory with a fresh Python process.

```bash
PYTHONPATH="$BENCH${PYTHONPATH:+:$PYTHONPATH}" python3 - <<'PY'
from unittest.mock import patch
import record_external as primary
import record_external_transfer as transfer
import record_external_archive as archive
import record_external_fresh as fresh
import record_external_retro as retro
import record_external_scale as scale
import record_external_visible as visible
import record_external_2021 as trial

def ids(*modules):
    return {int(v[0].split('/')[0]) for m in modules for v in m.INPUTS.values()}

with patch.object(primary, "main"):
    transfer.main()
prior = ids(primary, visible, fresh, scale, retro, archive)
new = ids(trial)
assert len(prior) == 108 and len(new) == 20 and prior.isdisjoint(new)
PY
```

The HTML runner supplies a table region extracted from the original annual filing to both tools. The XLSX runner supplies an entire native workbook. FIRST produces the common Librarian layouts once. The baseline and candidate use those same layouts, so the comparison isolates the records projection. The metadata control removes inline XBRL and renames inputs while preserving table cell text, order and spans. It compares the candidate and TableXtract each with its own original output.
