#!/usr/bin/env bash
# Use a clean library so the configured Tesseract engine gets the job.
# Arguments: language, source, new output directory. No system config changes.
set -euo pipefail
umask 077
if [ "$#" -ne 3 ]; then echo 'Usage: read-batch.sh ben INPUT NEW_OUTPUT' >&2; exit 2; fi
lang=$1
if ! [[ $lang =~ ^[a-z]{3}(_[a-z]+)?$ ]] || [[ $lang == osd ]]; then
  echo 'Use an installed Tesseract language code such as ben or sin.' >&2
  exit 2
fi
command -v tesseract >/dev/null
tesseract --list-langs | grep -Fx "$lang" >/dev/null || { echo "Missing Tesseract data for $lang" >&2; exit 2; }
: "${LIBRARIAN_BIN:?Set LIBRARIAN_BIN to the absolute path of the Librarian binary}"
: "${PDFIUM:?Set PDFIUM to the absolute path of the PDFium shared library}"
[ -x "$LIBRARIAN_BIN" ] && [ -f "$PDFIUM" ] && [ -e "$2" ] || { echo 'Check engine and input paths' >&2; exit 2; }
if [[ -e "$3" || -L "$3" ]]; then echo 'Choose a new output directory.' >&2; exit 2; fi
root=$(mktemp -d)
trap 'rm -rf -- "$root"' EXIT
printf '[processing]\nocr = "tesseract"\nocr_language = "%s"\n' "$lang" >"$root/read.toml"
export OMP_THREAD_LIMIT=1 OMP_NUM_THREADS=1 OPENBLAS_NUM_THREADS=1 MKL_NUM_THREADS=1
"$LIBRARIAN_BIN" --config "$root/read.toml" --library "$root/empty" parse "$2" -o "$3" --create-output --words --furniture --json --jobs "${JOBS:-2}" --pdfium "$PDFIUM" --ocr=selective
