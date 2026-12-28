# Independent private-use digit and label panel

These eight synthetic PDFs form two matched quartets. Each quartet uses a new draw of 32 signed amount strings, 16 four-letter status labels, and two faces. Both share a single register layout. A quartet contains clean mappings, one affected digit per face, four affected digits per face and all digits affected. In each damaged version every status letter also maps to a private-use scalar. Status words include visually confusable forms such as BOSS, LOSS, COST and SOLD, in the same fonts as the monetary values. The non-digit targets test harmful suggestions on ordinary text. Decimal separators, currency signs, parentheses and plus or minus signs stay intact.

* The Lora quartet uses an embedded Type 0 Identity-H system with identity glyph indexing and TrueType subsets retaining geometry and metrics.
* The Jost quartet uses embedded Type 0 with explicit CID-to-GID mapping and independently sampled character IDs.
* Each face has its own assignment of private-use code points. The authoring program generates ground truth from the visible text, advances and positions before assigning faulty metadata. Affected versions retain the same content stream and embedded font programs as the matching clean version.
* Both MuPDF and Poppler must reproduce each clean page's entire 144 dpi grayscale image exactly under every intervention. The engines independently recover the assigned text metadata at each amount and status box. Every clean digit must have visible ink in its advance region. The two clean renderings were visually reviewed. The test was prepared without inspecting the candidate, its predictions, or prior trial results.

## Scope

There are 64 independent amount placements before repeats, 256 in total after interventions, and 165 placements with damaged metadata. The panel contains 754 private-use digit positions, 1,266 intact digits and 384 private-use status letter positions. The layout and face-specific dependence means that placements cannot be treated as independent document samples. Results describe this stress test.

## Reproduction

Use Python 3.12, PyMuPDF 1.26.6, fontTools 4.61.1, pdftoppm 26.05.0 and pdftotext 25.03 in a new scratch directory, with assertions enabled. Set E to the folder containing these scripts. Set WRITER to the earlier matched TrueType trial's generate.py with SHA-256 df3625f89c1554356ce9ac968680d9bf32f68620ea2f4c7952a3828a421a441e. The new generator imports its PDF writer and rendering checks. It supplies the new layout, fonts, amounts, labels and mappings.

```sh
python3 "$E/generate.py" "$WRITER" corpus
python3 "$E/test_score.py"
```

Two independent generations reproduced the manifest digest `4bb2ee25cb3b36bac5dbe48544143cefb787ec68ead4bae1d35c4419ae504c5c`. Keep generated documents, labels and clean rasters in scratch. Pass the reader the corpus/pdfs directory alone. Supply one --words layout per document in BASE and one stem.audit.json per page in AUDIT. Each JSON array member uses page 1, the top-left PDF point coordinates x and y of the flagged glyph center, the single Unicode scalar original and a single ASCII digit proposed or null. An empty array reports no flags.

```sh
python3 "$E/score.py" corpus --layouts "$BASE" --audit "$AUDIT" > result.json
```

The scorer uses the frozen half-open advance intervals within each known row rectangle. It counts flagged positions once per target and accounts for outside coordinates, duplicates and source mismatches separately. Pua_labels and pua_label_flagged count individual letters. Labels and label_with_flag count whole labels. A unique suggestion with the matching original scalar contributes to correct_repairs if it restores the visible digit, wrong_repairs if it changes an affected digit to another wrong value, or damage if it changes a sound digit, symbol or status letter. Amount_metadata_plus_proposals_exact simulates applying these suggestions to the assigned metadata. It measures possible review outcomes. The scorer records the actual visible baseline from non-excluded word centers as amount_before_exact and its agreement with the intended metadata as amount_before_matches_metadata. It removes whitespace for whole-cell comparisons and retains signs, separators and currency.

Source font digests under /usr/share/fonts/truetype/artifacts follow. Fonts remain local.

```
7ed00e7c9cdf16ab7e2fd2361fe45d4f0b61263cd60aae398b27b7ee08108827  lora/Lora_400Regular.ttf
7d74015e950c2fb66519c7295b8155621d22200ae2ca2a4c6b43ce3c490cac87  lora/Lora_700Bold.ttf
5a2728ff94598c006a0f262d367216598076dc269fe20f78044843ef08b3842f  jost/Jost_400Regular.ttf
91be837d35c480fed6cf2eeab95f78f5d868dbce9bdfcbfcc065bd053be47f1b  jost/Jost_700Bold.ttf
```
