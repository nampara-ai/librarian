# Matched ASCII digit mapping trial

Ten synthetic PDFs cover two new templates, each rendered five ways. The Carlito variance table uses embedded Type 0 Identity-H with identity glyph indices. The Eczar product cards use embedded Type 0 with randomized character IDs and explicit CID-to-GID mapping. Both layouts mix regular and bold text. Random signed amounts include currency marks, thousands separators, decimal points and parentheses. The labels contain digit-like letters such as I, O and S.

| Arm | Regular digit targets in printed order 0 to 9 | Bold targets | Label metadata |
|---|---|---|---|
| clean | unchanged | unchanged | unchanged |
| one_face | ASCII 38 to 47 | unchanged | unchanged |
| two_shifts | ASCII 38 to 47 | ASCII 35 to 44 | unchanged |
| scattered | sampled punctuation | separately sampled punctuation | unchanged |
| mixed | A through J | ASCII 36 to 45 | punctuation sampled per face |

The scattered arm has ten distinct single-character targets per face. Adjacent digits never receive consecutive codes. True printed punctuation retains its original metadata in every arm, including collisions with mapped digits. This tests for false suggestions. The mixed arm also challenges the detector with printed product labels mapped to punctuation.

There are 58 original amount placements, 290 including repetitions, and 203 damaged amounts. Of 1,229 damaged digit positions, 1,047 map to punctuation and 182 to letters. The other targets include 516 intact digits, 885 intact currency, sign and delimiter characters, 532 intact product letters and 133 product letters mapped to punctuation. Face and layout vary together. Positions recur across arms. Results characterize this constructed test.

## Reproduction

In fresh scratch, set E to the directory containing these scripts and WRITER to the earlier digit-audit/synthetic/generate.py. Use LF checkout, Python 3.12.16 with assertions, fontTools 4.61.1, PyMuPDF 1.26.6, pdftoppm 26.05.0 and pdftotext 25.03.0. The writer and scoring manifest are SHA-256 pinned. Fonts in /usr/share/fonts/truetype/artifacts have the digests below.

```sh
python3 "$E/generate.py" "$WRITER" corpus
python3 "$E/test_score.py"
```

Two independent generations reproduced the complete tree, including truth.json SHA-256 e26049d5ebd0836cc83636239f2cd9ac74841f8349854ee9593e3a85d550db15. The generator fixes the visible text, placement and embedded fonts before assigning ToUnicode maps. MuPDF and Poppler each check the metadata in every cell and the pixel equality of the clean and altered pages at 144 dpi grayscale. The generator verifies visible ink in each printed digit interval on the clean page. Both clean renderings were visually reviewed. The panel was prepared independently of the candidate and predictions.

Pass corpus/pdfs alone to the reader. Supply the --words layouts in BASE and one stem.audit.json per PDF in AUDIT, including empty arrays. Each flag contains page 1, glyph center x and y in PDF points from the upper left, original as one Unicode scalar, and proposed as one ASCII digit or null.

```sh
python3 "$E/score.py" corpus --layouts "$BASE" --audit "$AUDIT" > result.json
```

The scorer matches flags to half-open advance intervals in known row boxes. It counts each flagged position once. It reports duplicate flags, original scalar mismatches and outside coordinates separately. Unique proposals with a matching source contribute to correct_repairs, wrong_repairs or damage. The alpha and punct counts subdivide altered digit outcomes by metadata character class. Amount_with_altered_digit_flag counts damaged amounts with at least one affected position flagged. Amount_corrupted_recoverable counts damaged amounts whose entire printed string could be restored by applying the proposals to known metadata. Amount_metadata_plus_proposals_exact also includes clean cells. These are simulations. Actual baseline measurements use non-excluded visible word centers and retain punctuation and signs while discarding whitespace. Confirm one complete, unskipped audit page per PDF before interpreting zero flags.

```
ca019755404c45627a8566915df99068949dc32ee2bce48d6aeee7542d2a0a89  carlito/Carlito_400Regular.ttf
51edbfa32d8af939913ae1f4ad0a5173e32083499218c133384638090295f0b0  carlito/Carlito_700Bold.ttf
b02912512bc1e8f6d1d2a552ad37b109bdbb93e37529c79a3e3b174abf8c9a3b  eczar/Eczar_400Regular.ttf
4cb6297024b3f804c4dc16469ea4f9b417f37eefd3db249a13140f403471d7a2  eczar/Eczar_700Bold.ttf
```
