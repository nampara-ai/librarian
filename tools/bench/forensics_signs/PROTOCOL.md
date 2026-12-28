# Prospective accounting sign panel

This is a controlled native PDF experiment about wrong signs, missing fields and physical ownership. The failure classes were known before construction. A separate evaluator generated the designs without access to the reader's predictions. Freeze the reader, score code, source key and protocol before opening any results. Retain the initial result for every build and avoid adjusting the reader to this panel. Future trials on these inputs are regression tests.

## Matched designs

Six distinct grids each have 12 labeled rows and four numeric columns. A vertical rule separates neighboring owners. The caption defines a solitary dash as missing and identifies leading minus, trailing minus and parentheses as credit notation. DejaVu Sans, Serif and Sans Mono each appear twice. Font size ranges from 9 to 11 points. Column pitch and the distance of the marker from the divider vary. All positions come from the authored drawing operations. PyMuPDF checks each glyph center and text in its cell. Poppler independently verifies each complete row including sign characters. The key retains a grayscale raster digest at 144 dpi and the BLAKE3 digest of each source.

Six alternating control rows are complete and each contains a printed zero. The six intervention rows each have one missing field directly before a target figure. The three internal dividers each carry two interventions on a page. The nine variants preserve the grid and digit positions. A sign near the left or right of a rule is assigned to its physical cell. The ASCII hyphen pair moves the same marker across the rule with unchanged digits. Distance from the rule to the marker center is 0.8 or 1.2 body ems.

| Mode | Prior field | Target |
| --- | --- | --- |
| blank | empty | positive |
| prior_hyphen | U+002D | positive |
| prior_en | U+2013 | positive |
| prior_em | U+2014 | positive |
| credit_hyphen | empty | detached U+002D |
| credit_minus | empty | detached U+2212 |
| credit_trailing | empty | trailing U+002D |
| credit_parens | empty | detached parentheses |
| credit_signed | empty | inline U+002D |

Each mode contains 36 target figures and 252 printed amounts. Across 54 one-page PDFs the panel has 2,268 amounts, 324 interventions including 180 credits, 324 explicit zeros, 324 missing fields and 108 printed missing markers. These repeated designs isolate a mechanism. They do not estimate error prevalence in financial reports.

## Endpoints

All counts are reported for the whole panel, each mode and each design. Each arm receives every input in the same order and its own output directory. Require one fresh native parse per source, no recovery or retry, complete accounting, source and layout digest agreement, all expected files and one consistent reader mode. The parent reader enforces the fresh parse log. The scorer verifies inventory, signatures, page count, character and word accounting, and disjoint amount links. A reported limit stays in the denominator.

* Primary ownership counts use the complete printed stub and exact heading path. Each amount requires a unique claim, correct signed decimal and amount format. A duplicate, an absent claim and a wrong value are distinct outcomes. Inspect target-only counts separately from stable controls. Count all offered values, claims outside the expected owners and invented amounts on missing keys.
* Trace checks locate native word-box centers inside the authored cells. Require the entire source word set and exact left-to-right text for the amount. A second check also requires the row stub and heading words. The declared-record adapter can omit header word IDs. The primary endpoint uses the same numeric and ownership criteria for both readers.
* Count ownership errors separately from sign errors. Locate each emitted amount by the native word boxes containing digits. Multiple contributing digit cells or missing digit anchors produce an unlocated claim. Physical exact requires a unique located value with the expected signed decimal. Report unrecovered negatives across all 180 credits, including absent, duplicate and wrong values.
* The conditional wrong-polarity rate divides reversed signs by uniquely located nonzero amounts. Always report the denominator and missing counts. An absent amount does not reduce the count of unrecovered negatives. Track positive figures acquiring a minus, credits losing a minus, marks used as part of another amount and claims spanning multiple owner cells. A fused native token can hide a physical boundary. Ownership and full-text trace criteria remain independent diagnostics.
* A missing marker is traced when a unique null slot at that key owns all and only the correct source words with the printed marker text. An invented claim on a missing key is counted separately. Absent slots yield no credit for reading a missing marker.
* Report wrong polarities lacking the table-level `ambiguous_sign` flag, and those lacking any warning after the universal `experimental` marker is removed. Broad alerts such as `unassigned_operand` and `reread_values` give no sign-specific credit. A table flag shows context-level notice only. It cannot establish that the specific corrupted figure was identified. All reversed signs remain errors.

## Replay

Use Python 3.12, PyMuPDF 1.26.6, blake3 1.0.12 and Poppler pdftotext 25.03.0. Source font digests are pinned in the generator. Run in a fresh private directory outside the repository. The local PDFs embed the fonts for testing. Keep PDFs, layouts, projected claims and individual cases private. Publish aggregate reports and scripts only. The input key SHA-256 is `5ab2e2e3e6ec0c88fd2467608493f1064fbc74a4f796277b783d2da2107f9d3a`.

```sh
umask 077
python -B tools/bench/forensics_signs/signs.py "$ROOT" --fonts /usr/share/fonts/truetype/dejavu
"$EXE" --library "$LIBRARY" parse "$ROOT/pdfs" --plain --words --furniture \
  --jobs 2 --create-output --pdfium "$PDFIUM" -o "$LAYOUTS" --json
python -B tools/bench/forensics/reader.py "$LAYOUTS" "$ROOT/pdfs" "$OUT"
python -B tools/bench/forensics_signs/signs.py "$ROOT" --layouts "$LAYOUTS" --projection "$OUT"
```

For the declared comparison use the same layouts and append `--declared "$EXE"` to the reader invocation with a fresh output path.
