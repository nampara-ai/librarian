#!/usr/bin/env bash
# Preserve the frozen worker options. Select a different library only on optical passes.
set -euo pipefail
: "${SCAN_TARGET:?set SCAN_TARGET to the absolute CLI path}"
: "${SCAN_LIBRARY:?set SCAN_LIBRARY to the installed optical library}"
if [[ "${1:-}" != "--library" || $# -lt 3 ]]; then echo "Expected --library PATH ..." >&2; exit 2; fi
library=$2
shift 2
for arg in "$@"; do
  if [[ "$arg" == "--ocr=selective" ]]; then library="$SCAN_LIBRARY"; fi
done
PATH="$WORK/missing-ts" exec "$SCAN_TARGET" --library "$library" "$@"
