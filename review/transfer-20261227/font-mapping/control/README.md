# Independent typeset-number control

The source is [Novartis in Society Integrated Report 2024](https://www.novartis.com/de-de/sites/novartis_de/files/novartis-integrated-report-2024.pdf), page 19. This check covers 50 printed numbers in the right-hand financial tables. The 17 in the 2023 column use embedded Type 1 glyphs with a .tab suffix. Their ToUnicode map contains the corresponding digits. Score these separately from the other 33 numbers, which include a negative change.

This is a preservation check for a working text layer and one specific font. A successful score cannot quantify repair of a missing or damaged mapping. The sample was chosen by inspecting embedded fonts and visually identifying a dense table. The values and boxes were marked by hand from the 4x raster using the source page crop (630, 230, 805, 505) in PDF points. Printed spaces are grouping marks. The comparison removes whitespace, equates minus variants, and requires the entire remaining string including decimal places. Every selected target is scored. A missing file fails all of them.

Use Python 3.12, PyMuPDF 1.26.6 and curl. Set E to this script folder. Use a new scratch directory. Run Python without optimization so the verification checks execute.

```sh
python3 "$E/prepare.py"
python3 "$E/score.py"
```

The preparation step verifies the source digest and extracts page 19 into pdfs. It compares the source and slice content streams and their MuPDF grayscale rasters at 144 dpi. The reference check independently reads every target from the generated page with MuPDF and verifies unique source character sequences for the 17 tabular entries. The two tested generations produced the same page digest, 645317d02c90ccb9018d8b6bad2ba535fe11181e4abad42e7edc6aa766e54c8a, and manifest digest, 7c46ac46fe9f4917fc6608dbb85344d93bc787297dca8fd0b523d2b072879a67.

Process pdfs through the same ordinary --words pipeline on both revisions. Supply their separate layout output directories in order.

```sh
python3 "$E/score.py" "$BEFORE" "$AFTER"
```
