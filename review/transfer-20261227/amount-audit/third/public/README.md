# Independent sign-spacing challenge

Four public reports from four fresh publishers contribute 58 complete cell labels and 55 distinct strings. The collector screened the report hosts and SHA-256 hashes against 940 metadata files, including previous punctuation cohorts. Native punctuation counts, available ToUnicode maps, rendered previews and the horizontal distance from signs to digits guided selection. The collector read all labels directly from images before source text cross-checks. All selected cases stayed in the test. No production code or predictions entered selection.

## Coverage

| Page ID | Cells | Visual coverage |
| --- | ---: | --- |
| p001 | 15 | Two identical parenthesized totals at separate positions and 13 unsigned amounts |
| p004 | 15 | Five left-aligned minuses 36.3 to 49.9 points from the first digit, ten unsigned values |
| p011 | 12 | Six tightly joined negatives and six unsigned values, including a separate arithmetic operator column outside the selected cells |
| p013 | 16 | Six left-aligned minuses 20.2 to 43.3 points from the first digit and ten unsigned values in two tables |

Gaps use the left edge of the first digit's character box minus the right edge of the sign box on the original source. The two parenthesized cells have adjacent opening signs. Wide gaps occur on minus signs alone. The p004 report shares an Italian reporting format with an earlier cohort. All four reports are Italian and the sample favors decimal commas and grouped integers. Repeated strings, shared templates and shared page fonts limit generalization.

## Reproduction

With Python 3.12, PyMuPDF 1.26.6, Poppler pdftoppm 26.05.0 and curl installed, run from the directory holding the recipe and truth.

```sh
python prepare.py /tmp/sign-final
cmp proof.json /tmp/sign-final/proof.json
cmp proof-color.json /tmp/sign-final/proof-color.json
```

The script downloads missing source reports over HTTPS or reads cached reports from `/tmp/sign-final/cache/<id>.pdf`, then checks pinned SHA-256 digests. Output hashes may vary by tool version and platform. Truth page numbers identify the one-based full report page. Isolated files in `original` and `altered` each have one page. The visual labels use top-left PDF points in x0, y0, x1, y1 order. Previews used 1.15 pixels per point, plus a 2.4x detail view of the bottom table on p013. Score complete strings, ignoring whitespace and normalizing U+2212 to ASCII hyphen. Keep every visible sign and separator. Currency symbols lie outside the rectangles.

## Verification and limits

The injected ToUnicode transform maps parentheses to U and V, minus to Q, comma to slash and point to asterisk across each mapped font. The script checks every changed destination and verifies byte-identical unrelated raw streams and unchanged object dictionaries outside the changed streams. All original strings must extract as transcribed and every altered string must show the intended change.

Every PDF pair must match pixel-for-pixel in MuPDF with ICC handling on and off, and separately in Poppler, all at 144 dpi. Single-page extraction omits an sRGB output profile from the p001 report catalog. This changes source colors under default MuPDF color management. The additional comparison of the full-report source page against both isolated versions uses ICC handling off on all four cases. The initial treatment manifest in `proof.json` preserves the historical field name `mupdf_source_and_pair_rgb144_sha256`. Its value is the color-managed hash of the isolated pair. On p001 this hash applies to the isolated pair alone. The supplemental `proof-color.json` records separate hashes for the full-report and managed-pair comparisons explicitly.

The fault is synthetic. These targeted cells test the effect of sign spacing and repeated accounting patterns. They cannot establish the real-world frequency of corrupted font maps.
