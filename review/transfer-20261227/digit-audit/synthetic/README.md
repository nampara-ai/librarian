# Fresh digit-mapping challenge

The panel was built independently of the reader. Its selection, original strings, coordinates, PDF files and paired raster checks were frozen before scoring. The generator and evaluator used no Librarian predictions or adjusted parser code. All input pages are synthetic. Each of three layouts carries four related metadata states, for 12 files and 240 signed-amount placements. There are 60 distinct source placements, 120 negative placements including repeats and 1,304 digit positions. These interventions can measure transfer across encodings and families. They cannot estimate natural prevalence.

## Design

* The operating adjustments table uses embedded simple TrueType with WinAnsi and Open Sans.
* The register uses Type 0, Identity-H, Identity CID-to-GID and Merriweather. These subset programs retain TrueType geometry and metrics with the cmap, post and name tables removed.
* The slips use Type 0, Identity-H, an explicit CID-to-GID stream and Lato. Character IDs are sampled independently of glyph indices.
* Each layout has a regular and a bold face. A source has a correct version, a version with an independently sampled pair of digits swapped in each face, a version with every digit destination changed in both faces, and a version with the regular face fully changed and the bold face left correct. Only the ToUnicode destinations and resulting PDF container offsets and lengths vary across a matched quartet.
* The reference authoring code positions the text from advance widths. Signs include plus, minus and accounting parentheses. Dollar signs, grouping commas and decimal points remain fixed. The outcomes include 133 amounts with incorrect text metadata and 107 unaffected amounts, 564 wrong digit destinations at printed positions and 740 sound positions.
* MuPDF and Poppler must each match the complete grayscale page raster to their own clean reference at 144 dpi. Both engines must also emit the intended metadata text in each amount rectangle. The clean reference must contain ink at every digit. The generator exports three reference images outside the parser input directory. A visual pass checked those images. The auditor saw no parser output.

## Reproduce

Use Python 3.12, PyMuPDF 1.26.6, fontTools 4.61.1, pdftoppm 26.05.0 and pdftotext 25.03. Run with assertions enabled in a fresh private scratch directory. E is the absolute directory containing these scripts. Keep the manifests and clean reference images separate from the PDF input folder.

```sh
python3 "$E/generate.py" corpus
python3 "$E/test_score.py"
```

Two independent builds yielded manifest SHA-256
`e9a6cb9820c82f499e9ef8188036873742988bc4e60892293ba172990d091ea4`.
The scorer pins that digest and every PDF. Use the PDF files in corpus/pdfs for the parser. Supply BASE with one --words layout JSON per PDF and AUDIT with one matching stem.audit.json per PDF. Empty flag lists are required when there are no reports. Each JSON list member has page 1, x and y at the printed digit center in top-left PDF points, original as the single observed ASCII digit and proposed as the single candidate ASCII digit or null for detection alone.

```sh
python3 "$E/score.py" corpus --layouts "$BASE" --audit "$AUDIT" > result.json
```

Optionally pass `--after "$UPDATED"` for observed downstream performance. No candidate is executed by the scorer.

## Interpretation

The scoring windows and expected character advances are defined before opening any results. Matching uses half-open x intervals for each advance and the predetermined amount's y range. Hits and false_flags count distinct tagged positions on wrong and sound digits. Missed and sound_untouched count the remainder. Repeated matches count in duplicate_flags. Positions outside every digit interval count in outside_digit. These categories account for all emitted flags. A mismatched original is recorded in source_mismatch. The original field is checked against the intended extraction metadata. Proposals are admitted only for a unique flag at a digit with a matching original.

Correct_repairs, wrong_repairs and damage count admitted proposed changes that would restore a wrong digit, leave a different wrong digit, or damage a sound digit. Metadata_plus_proposals_exact applies these edits to the known encoded text as an isolated counterfactual. Actual before_exact and optional after_exact use visible non-excluded word centers within each amount box and compare the full printed string after whitespace removal. Every sign and separator matters. Before_metadata_match tracks agreement with the assigned extraction metadata. Cross-check this number before attributing a gain to the reader. Ratios should use their correct denominators, including every unflagged wrong digit.

## Fonts

Fonts stay local. The generator expects these files under /usr/share/fonts/truetype and records source and embedded program hashes in the manifest.

```
e64e508b2aa2880f907e470c4550980ec4c0694d103a43f36150ac3f93189bee  open-sans/OpenSans-Regular.ttf
5894a3649b213cf5b2d673b6e7a871815fd1d120fa68a463592f27db14eae323  open-sans/OpenSans-Bold.ttf
f1541057f1765ffa5ee7eb873f01bec1dd2238c85a8b1602c462fd8eda92b6df  artifacts/merriweather/Merriweather_400Regular.ttf
d9587d1266fb18da859f44a0ada7bdc5e7cb68af29ea87aa7caab2607cd74579  artifacts/merriweather/Merriweather_700Bold.ttf
e82542aed8293f49fc83c4aaea566b1f6b4fc7a9ab5da11e6fb9bc0973b5324b  artifacts/lato/Lato_400Regular.ttf
d7f0b7f2570f2f28b504da1181b4d71b1420b10be2c4fd690927f1c8ee3b19c3  artifacts/lato/Lato_700Bold.ttf
```
