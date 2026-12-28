# Matched PDF font metadata experiment

This is a synthetic stress test of the signed amount at a printed position. The experiment contains three groups of 26 related pages. Each group shares 24 amounts at the same positions. A full set has 78 pages, 1,872 amount placements and 884 negatives. Independent evidence is limited to three text sets, three Type 1 faces, three TrueType controls and one layout. All failure rates describe these interventions. No claim about production frequency follows from their mixture.

## Design

A fresh seed (1849831569) fixes each face's numbers, character-code assignment and document IDs. Every PDF gets an opaque name. Each document has one ordinary text layer. The code embeds the matching printed outlines with PDF Type 1 font metadata. The font program and Differences dictionary use the same glyph names. Glyph codes occupy a shuffled run in the uppercase ASCII range. The operands use PDF hex strings. Each face uses the same glyph code allocation for all interventions.

Each Type 1 face has a 5 by 5 design. Glyph names are ordinary Adobe names, digits with .tnum or .lnum suffixes, uniXXXX.alt names and opaque gNNN names. ToUnicode mappings are correct, absent, replaced with U+FFFD, private-use, or plausible conflicting digits. The last condition deliberately substitutes a different digit for every printed digit in text metadata. The printed shape stays unchanged. This last group measures wrong numeric risk when the metadata appears usable. Opaque glyphs without usable mappings provide little independent evidence for text extraction.

Each condition occurs on three faces, which gives 72 target placements per condition. The separate TrueType pages have valid mappings. The summary groups the 18 pages with valid mappings as controls, 15 pages with conflicting digit mappings, 36 pages with descriptive glyph names and unusable mappings, and 9 pages with opaque names and unusable mappings.

For each face the generator also makes a control using a separate code allocation and ordinary Adobe names. Poppler and MuPDF must recover each reference amount. For every Type 1 input both engines must match their own control raster byte for byte over the entire page at 144 dpi grayscale. For each TrueType page both engines must extract every amount correctly. All cells must contain visible ink. This checks the physical intervention using independent PDF readers. A third renderer could disagree.

## Run

Use a new working directory outside the checkout. Set E to the folder containing these scripts. Use normal Python with assertions enabled.

```sh
python3 "$E/generate.py" corpus
python3 "$E/test_score.py"
```

Give the two parsers the contents of corpus/pdfs with identical settings and the ordinary --words option. Keep the truth manifest away from the parser. Pass the two directories of resulting layout files in chronological order.

```sh
python3 "$E/score.py" corpus "$BEFORE" "$AFTER" > comparison.json
```

The scorer checks the inventory digest and each PDF digest. It reads the page word boxes, selects word centers inside each printed amount rectangle and concatenates the fragments from left to right. Every fragment in that rectangle contributes. Whitespace is ignored. The complete token must parse as an ASCII US amount in integer cents with optional grouping, dollar sign, explicit sign, U+2212 or accounting parentheses. The comparison uses exact cents including the sign. The literal count separately preserves printed punctuation after whitespace removal. Absent files, empty boxes and unreadable amounts fail. A plausible wrong number is counted separately. Newly wrong numeric outputs include conversions from unreadable to incorrect numeric. Remaining failures include regressions. Classification reflects raw words, with no inference about downstream review, table records or warning flags.

Two clean generations produced inventory SHA-256 `062bc2fb90ec3d20f5f22904207bdeda595d8ecf51a7f7df99f49f0c2b4c2be1`. The inventory includes rendered pixels as digests. Font and renderer versions can affect reproducibility. The test environment used Python 3.12, fontTools 4.61.1, PyMuPDF 1.26.6, Pillow 13.0.0, ReportLab 4.4.10, pdftoppm 26.05.0 and pdftotext 25.03.0. The following fonts were installed locally. The generator embeds subsets during local runs.

```
9b494780baf0161d3fc8fba4953f504199d63153d320d61c2375ea73c5a881e3  /usr/share/fonts/X11/Type1/NimbusRoman-Regular.pfb
5b8d9ada4eba53c6034aca723e4317d1d2f46ff9b7ff15afbfabb23797c55915  /usr/share/fonts/X11/Type1/NimbusSans-Regular.pfb
49d0a528458cab48c8c4df850d182b3cf312d2b8a056a0dfae5202fc1f005dc1  /usr/share/fonts/X11/Type1/NimbusMonoPS-Regular.pfb
8cb29f7db250ebb2551a6ce2c1e0bfd5a0eb520e9e233370db0493e82e1f36f7  /usr/share/fonts/truetype/dejavu/DejaVuSerif.ttf
57f73e11f51999432bf7ab22ce55b6f945d5eca1bf824404cfa9ec2e3718c84e  /usr/share/fonts/truetype/dejavu/DejaVuSans.ttf
54bf827eb99404e8f430c330ad30f063334f637eba0109b6a18d4f566a8e9dd8  /usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf
```
