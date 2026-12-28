# Open-column sign transfer panel

Six public financial reports provide 122 labeled positions. There are 112 numeric fields and 10 separate dash placeholders. Two numeric controls contain digits alone, so 110 numeric strings and all 10 placeholders change under the injected mapping. The 29 detached negatives come from two Colombian publishers.

| ID | Publisher | Report page | Wide | Compact | Currency | Plain | Dash |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| r063 | Colombian Ministry of Culture | 5 | 15 | 0 | 0 | 17 | 0 |
| r101 | Nederlandse Klinefelter Vereniging | 10 | 0 | 0 | 0 | 10 | 5 |
| r102 | Sparta Delft | 5 | 0 | 0 | 11 | 0 | 0 |
| r354 | CRA2A | 13 | 0 | 2 | 0 | 14 | 2 |
| r557 | Superintendencia de Transporte | 7 | 0 | 8 | 0 | 6 | 2 |
| r559 | Fondo Nacional de Estupefacientes | 16 | 14 | 2 | 0 | 13 | 1 |

## Collection and scoring

An independent collector searched public non-English financial reports, screened the host names and full-report hashes against 1,345 prior and concurrent metadata files, and reviewed page previews. Repeated left-aligned minus signs, spacing, absent vertical rules and neighboring columns guided selection. The collector transcribed visual labels, checked the rows above and below and cross-checked every label with source text before locking. One manual transcription error on r354 was corrected from a 6x rendering before the freeze. No production code or predictions informed selection.

Source page numbers are one-based. The isolated PDFs have one page each. Rectangles use top-left PDF points in left, top, right, bottom order. Strip whitespace and normalize U+2212 to ASCII hyphen. Preserve parentheses, decimal places and grouping punctuation.

* Wide negatives have a detached minus on the same baseline, with 13.225 to 41.660 points between the sign box and the first digit. Most minuses sit closer to the preceding balance than to the change they mark.
* The 12 compact signed amounts include ten parenthesized fields and two leading minuses.
* Every currency rectangle includes its euro sign. The `printed` field includes that symbol and the `amount` field preserves the numeric text and any minus after the symbol is removed. Two currency values are negative.
* Each `dash` label is a standalone placeholder with `amount` equal to a single hyphen. Evaluate placeholders separately from numeric fields. A nearby placeholder must not turn the next positive field negative.
* The collector found no unambiguous wrapped signs in the selected open tables. This panel cannot measure wrapped-sign recovery.

A post-lock cross-check found that all 29 wide signs agree with the direction of change between their adjacent balance columns. Of those, 28 match subtraction exactly. The r063 row displaying 51.001.840 and 72.628.900 prints -21.627.059. Its displayed balances subtract to -21.627.060. The visual label retains the printed value, reconfirmed at 8x.

## Reproduction

With Python 3.12, PyMuPDF 1.26.6, Pillow, curl and Poppler pdftoppm 26.05.0, run in the directory with the recipe and truth.

```sh
python prepare.py /tmp/orbit-pairs
cmp proof.json /tmp/orbit-pairs/proof.json
```

The recipe downloads missing reports over HTTPS, verifies each full-report digest and writes `original/<id>.pdf` and `altered/<id>.pdf` beneath the output directory. For offline use place full reports in `cache/<id>.pdf` there. A second full download reproduced the proof exactly. Tool versions and platforms can affect output digests.

## Mapping and image integrity

The mapping changes opening and closing parentheses to D and E, hyphen and minus to R, comma to slash, and point to colon. Existing ToUnicode streams receive destination edits. Simple TrueType fonts with WinAnsi encoding and no map receive a new explicit WinAnsi-based ToUnicode map carrying the same substitutions. The recipe verifies every labeled original and transformed field, the modified mappings, and the unrelated object dictionaries and raw streams.

All source and isolated decoded page content streams match byte-for-byte. At 144 dpi with ICC disabled, single-page isolation changed channel intensities by at most 2/255 on r354 and 4/255 on r559. The other four source pages match exactly. Every isolated original and altered pair is pixel-identical under MuPDF with ICC both on and off and independently under Poppler. These injected faults test punctuation recovery. Two issuers and a single family of comparative financial tables supply all wide examples, which limits generalization.
