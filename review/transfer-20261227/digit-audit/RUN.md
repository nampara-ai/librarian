# Replay the position checks

Run from fresh scratch on Linux. The preparers need network access for the specified public documents unless cached. Parser and digit-audit runs use staged local assets. Keep downloaded PDFs, derivatives and parser output outside the checkout. Use LF line endings, Python 3.12 with assertions enabled, PyMuPDF 1.26.6, fontTools 4.61.1, curl, Poppler pdftoppm 26.05.0 and pdftotext 25.03. The panel READMEs give local font paths and fingerprints. PDF generators use those local fonts. The raw writer digest is also checked.

The native baseline is 428391b. Revision 86c6dbc has identical crates. The first number check used 0c767b3, the private-use follow-up 79d8dc2, the offset experiment d37c9a4 and the expanded standard sheet 4a6386a. Build the baseline, d37c9a4 and 4a6386a with the same Cargo.lock and profile. The tests here used Linux x86_64, the Rust 1.96 compiler with cached dependencies, direct builds of the native and CLI crates, eight codegen units, opt-level 0, release assertions disabled. The native audit module was also compiled in isolation using the parser geometry and visibility helpers for the first readings and full-corpus replays. Some replays used optimization. All 67 native library unit tests passed with a direct Rust test build. It excludes the full Cargo suite and native Mac testing.

Set V to this directory in the final checkout, LIB to the local engine root and PDFIUM to the shared library. The library used here had SHA-256 `7670b3c597b02dfa3f98b23b49c3bb52536312f1ea686b739321731b6011f5a9`. Set BEFORE to the absolute path to the baseline CLI. Set INITIAL and EXPANDED to the absolute d37c9a4 and 4a6386a executables. Export all six variables. Use fresh scratch paths for each replay. The grouped-table follow-up has its own [replay directions](groups/README.md).

## Prepare the shared inputs

```sh
F="$V/../font-mapping"
mkdir numreal typehold pua_hold shifted_hold crosshold untouched public
(cd numreal && python3 -B "$V/public/prepare.py" && python3 -B "$V/public/natural.py" && python3 -B "$V/public/test_preparation.py" && cmp proof.json "$V/public/proof.json")
(cd typehold && python3 -B "$V/synthetic/generate.py" corpus && python3 -B "$V/synthetic/test_score.py")
(cd pua_hold && python3 -B "$V/private/generate.py" "$V/synthetic/generate.py" corpus && python3 -B "$V/private/test_score.py")
(cd shifted_hold && python3 -B "$V/shifted/generate.py" "$V/synthetic/generate.py" corpus && python3 -B "$V/shifted/test_score.py")
(cd crosshold && python3 -B "$V/crossover/generate.py" corpus && python3 -B "$V/crossover/test_score.py")
(cd untouched && python3 -B "$V/untouched/prepare.py")
(cd public && python3 -B "$F/public/prepare.py")
python3 -B "$F/development/acquire_font_dev.py" development
```

The shared input directories supply the six paired parser groups, the new standard-face experiment, 309 unaltered publisher pages, 165 financial development pages and two exposed natural diagnostics. The credit union control uses selective OCR for a word-box overlap screen. The digit command itself never needs OCR.

## Score both versions

```sh
set -eu
for arm in initial expanded; do
    mkdir "$arm"
    (
        cd "$arm"
        for dir in numreal typehold pua_hold shifted_hold crosshold untouched public development; do
            ln -s "../$dir" "$dir"
        done
        AFTER="$INITIAL"
        if [ "$arm" = expanded ]; then AFTER="$EXPANDED"; fi
        export AFTER
        sh "$V/replay.sh" "$arm"
    )
done
```

The driver requires complete, ordered page records and validates page counts. The context check rejects skips in every small intervention arm, preserves skipped-page counts on the natural documents and checks a selected page against the whole-report results. It compares the old financial labels in page coordinates. The default parser comparison checks source hashes, all page objects, reconstructed documents, fonts, outlines and exact Markdown. It omits timing and run metadata. `results/default.json` is shared across the two revisions. Each replay compares its own scores byte for byte with the committed ones. OS font substitution and rendering differences can affect scores.

## Reproduce Finance Bro's counterexample

Use that branch's own locked generator and scorer at [8428fae](https://github.com/nampara-ai/librarian/tree/8428fae2cd43ce8bdddfa603d129646879c63d63/tools/bench/record_digit_partial). Set BENCH to the absolute tools/bench directory from that checkout. The scripts require the Python blake3 module. This run used the equivalent prebuilt Rust blake3 library through a local Python shim. The generated key SHA-256 matched `581cb103d8dc3bcd4a6e0cfa94b0d4df63e43d55dc80b372cc9cb50068ed2b87`.

```sh
python3 -B "$BENCH/record_digit_partial/partial.py" fares
python3 -B "$BENCH/record_digit_partial/optical.py" fares "$INITIAL" "$PDFIUM" > before-fares.json
python3 -B "$BENCH/record_digit_partial/optical.py" fares "$EXPANDED" "$PDFIUM" > after-fares.json
python3 - "$V" <<'PY'
import json, sys
from pathlib import Path
expected = json.loads((Path(sys.argv[1])/'results/fares.json').read_bytes())
for k, name in [('original', 'before'), ('expanded', 'after')]:
    assert json.loads(Path(name + '-fares.json').read_bytes())['results'] == expected[k]
PY
```

The earlier scores, including face-specific false alarms, reproduced Finance Bro's original published counters. His partial-map test measures substitutions within authored cells by multiplicity. The new crossover additionally pins the exact glyph position.
