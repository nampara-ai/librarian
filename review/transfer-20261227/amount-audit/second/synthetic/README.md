# Independent accounting spacing panel

Five new layouts put 20 authored values each through the same seven ToUnicode interventions as the first sign trial. This yields 700 placements over 100 source cells in 35 one-page PDFs. The preparer worked independently of the detector and its scores. Two builds matched byte for byte. All 85 nonzero source values have unique magnitudes and none shares an absolute numeric value with the first trial. A printed zero, a parenthesized zero and a standalone dash recur in each design.

## Geometry

| Design | Layout | TrueType faces | Encoding | Size in points | Convention |
|---|---|---|---|---:|---|
| depot | Tight inventory rows with five columns | Oswald regular and bold | WinAnsi | 7.1 to 8.0 | 1,234.56 |
| trust | Five quarterly mini-tables | Playfair Display regular and bold italic | Type 0 identity | 13.5 | 1.234,56 |
| rental | Staggered ledger | Space Grotesk regular and bold | Type 0 indexed | 14 to 17 | 1,234.56 |
| yard | Two ten-entry panels | Work Sans italic and bold | Type 0 indexed | 10.5 to 15 | 1.234,56 |
| farm | Paired columns in two sections | Fraunces regular and bold | Type 0 identity | 8.6 to 11.4 | 1,234.56 |

Identity uses an anonymous subset with the same glyph indices as the PDF character codes. Indexed uses an explicit CID-to-GID stream with randomized character IDs. The first and alternate face in each layout carry independently embedded programs. The proof gives the geometry, ordered face assignments, font paths, local font hashes and subset hashes.

Each design includes five parenthesized amounts, three leading minus signs, two trailing minus signs, three explicit positives, six unsigned values and one isolated dash. There are 521 visible decimal digits, 130 comma or point glyphs, 50 parentheses, 30 hyphens and 15 plus signs on the controls. The numeric values span zero to three fractional places.

The amount offset in each target list, starting at zero, modulo five selects additional sign spacing in em units from [-0.022, 0, 0.26, 0.76, 1.45]. This is a change to the advance in the PDF TJ operator. Visible white space also depends on the font. The layout applies the change after an initial plus, minus or opening parenthesis and before a final minus or closing parenthesis. Each distance has five parenthesized values and five minus-signed values across the five designs. Plus signs vary by distance. Values without a sign and isolated dashes have no added spacing.

## Locked variants

| Mode | Intervention | Changed placements of 100 |
|---|---|---:|
| clean | Correct ToUnicode | 0 |
| swap | Exchange commas and periods | 95 |
| sign | Exchange plus and minus and map parentheses to square brackets | 70 |
| erased | Map punctuation, signs and brackets to spaces | 100 |
| intrusion | Replace grouping marks with minus, decimal marks with plus, minus with decimal and plus with grouping | 100 |
| different | Swap separators on the first face and remap signs to letters on the second | 79 |
| shift | Remap digits to letters, exchange separators and substitute signs and brackets | 100 |

The inventory has 544 altered and 156 intact placements. The 56 intact placements in altered pages serve as spillover controls. Expected metadata excludes spaces, so five erased dashes have empty metadata. Keep these targets in the denominator. The verifier uses PyMuPDF's TEXT_INHIBIT_SPACES flag to exclude spaces inferred from geometry. It preserves actual U+0020 replacements for character checks.

Within each design every rendered variant matches the clean control in each of two renderers. The two builds reproduced the entire output tree. The generator verifies extraction in known rectangles with MuPDF and Poppler, pixel equality within each renderer at 144 dpi grayscale, and ink in each printed mark interval at 288 dpi. The verifier checks the fixed inventory, PDF bytes, page program digest, both renderer hashes and extracted glyph centers. A visual pass checked the five control layouts.

## Reproduction

Use Python 3.12, PyMuPDF 1.26.6, fontTools 4.61.1, pdftoppm 26.05.0 and pdftotext 25.03.0, with the local TrueType sources listed in proof.json under /usr/share/fonts/truetype. Set E to this directory and WRITER to the earlier digit-audit/synthetic/generate.py with SHA-256 df3625f89c1554356ce9ac968680d9bf32f68620ea2f4c7952a3828a421a441e. Use LF source files, a fresh scratch directory and assertions enabled.

```sh
set -eu
python3 -B "$E/generate.py" "$WRITER" corpus
python3 -B "$E/verify.py" corpus
```

The truth.json SHA-256 is c72e9741542fe07be252efa2a44b496bda0c4318cbd0a869802ec1de453b72a9. The proof.json SHA-256 is ab10fdf7e3aca61c7293d6ee101ff09e9ca367465612faa57f9666f67481d417. Pass corpus/pdfs alone to the candidate. Keep generated files and renderings in scratch.

These designs reuse the intervention families and the PDF writer from the earlier panel. Each spacing level shares cases across maps. Face, glyph geometry, size, location and layout vary together. The wide gaps test ownership in known cells, including visually detached signs that could be ambiguous in a real statement. This panel cannot establish the correct accounting interpretation, automatic table ownership, natural defect prevalence, OCR accuracy or performance on unfamiliar corruption families.
