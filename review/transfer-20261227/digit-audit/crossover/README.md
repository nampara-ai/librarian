# Matched Base 14 digit crossover

This independent synthetic trial holds the monetary strings, glyph codes, amount origins, page geometry, and interventions constant across all twelve Latin Base 14 faces. Each face has one clean and one damaged Type 1 page. Every page repeats the same ten amounts at 9, 12 and 16 points. Each size has six occurrences of every numeral, with signs, dollars, separators and parentheses. Amounts come from seeded permutations of a balanced pool of digits.

Both pages give 2, 4, 8 and 9 explicit glyph names in WinAnsi Differences. The other digits inherit their names. The clean page carries correct ToUnicode. Its partner exchanges 0 with 6 and 4 with 9, pairing one inherited and one explicit exchange. This extends the partial mapping trial at commit 8428fae. Each face has a third in-memory reference using plain WinAnsi without Differences or ToUnicode. MuPDF and Poppler independently require exact 144 dpi gray raster equality to the reference. MuPDF also checks the assigned text of each authored cell. The manifest contains reference PDF and raster hashes, PDF hashes, glyph advances and printed strings. The generator used no candidate results.

| Per arm | Pages | Amounts | Affected amounts | Intact digits | Changed digits |
|---|---:|---:|---:|---:|---:|
| Clean | 12 | 360 | 0 | 2160 | 0 |
| Swap | 12 | 360 | 324 | 1296 | 864 |

Each face and size has 60 intact digits in clean, 36 intact and 24 changed in swap. Nine of the ten strings contain at least one changed digit on swap pages. Only ten unique amount strings are tested. Size and vertical block position vary together. Base 14 substitution depends on the rendering environment. The face comparison is paired within each size. The rates describe these repeated synthetic instances.

## Reproduction

Use Python 3.12.16, PyMuPDF 1.26.6 and pdftoppm 26.05.0 in fresh scratch with assertions enabled. Set E to this script directory.

```sh
python3 "$E/generate.py" corpus
python3 "$E/test_score.py"
python3 "$E/score.py" corpus "$LIB" "$PDFIUM" > result.json
```

Two builds reproduced the entire tree and the locked key.json SHA-256 cf8623daecbde866400d6c899d87f168f7fe8dc74cf387d024b89bf3c3dbec60. To score saved files, replace the two binary paths with one directory containing stem.audit.json for each PDF. Native audit objects must include an unskipped page with a matching count of findings and unique source indices. Bare finding arrays mark coverage unverified.

The scorer uses the top-left PDF point center of each flag and the printed advance intervals of each cell. It rejects mismatched source characters and duplicate assignments. The false_alarms table counts suggestions on intact digits by arm, face, size and confusion. Outside and symbol flags are separate. All_errors_supported counts affected amounts with every required suggestion correct and no other glyph flagged in the cell. Missing sparse counters indicate zero. Page sampling and coverage are available at the arm and arm/face levels. The self-test uses fabricated correct proposals for every changed digit and a deliberate false suggestion for every printed 1.
