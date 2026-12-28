# Column ownership under different PDF text encodings

Seed 6109358225701. Four newly authored ledgers contain 144 source cells. Every cell has four drawn borders. Five encodings per ledger yield 20 intact, single-page PDFs and 720 observations. All five encodings of each design render identically at 144 dpi in both MuPDF and Poppler. Two complete builds matched byte for byte.

## Matched comparisons

| Mode | Body text objects across the four ledgers | Intervention |
| --- | ---: | --- |
| row | 51 | One PDF literal string and one Tj instruction per row. Literal ASCII spaces run across physical cell boundaries. |
| cells | 144 | One text object per cell in reading order. All original padding stays. |
| trimmed | 136 | One object per occupied cell. Outer padding is removed and the origin adjusted. Internal spaces stay. |
| shuffle | 144 | Padded cell objects emitted in a deterministic permutation. |
| scatter | 250 | Padded runs emitted in shuffled waves. Later pieces of an amount can follow text from other cells and rows. |

The scatter mode preserves within-cell character order. Each fragment contains at most one nonblank run. The changes affect only the representation of the ledger entries. Reference terms, positions, borders and ink remain fixed.

Compare row with cells for grouping, cells with trimmed for outer whitespace, and cells with shuffle for content-stream order. Compare shuffle with scatter for sensitivity to fragmentation and interleaving. A PDF library may itself merge runs or remove repeated spaces. The last comparison changes both fragmentation and order. Treat the 144 positions as the source sample and the modes as paired observations. A reader can have the same failure in all modes.

## Designs and cases

| Design | Typeface | Structure | Convention |
| --- | --- | --- | --- |
| orchid | Noto Mono | Twelve separated rows of three | Dollar, comma groups and decimal point |
| ferry | DM Mono Italic | Two sections of nine rows of two | Euro, period groups and decimal comma |
| glass | Liberation Mono Bold | Nine rows of four | Pound, literal space groups and decimal point |
| linen | DejaVu Sans Mono Bold | Three sections of four rows of three | CHF, apostrophe groups and decimal point |

Every design also includes explicit space-grouped examples. The writer uses embedded TrueType faces with WinAnsiEncoding and a declared 600-unit advance for ledger entries. The fixed pitch gives identical cell positions across modes, including the DejaVu face whose native advance rounds to 602 units.

The sources contain 108 distinct eight-digit monetary values with two decimals, 24 standalone hyphens denoting zero, four long dashes for no entry and eight missing slots. There are 48 negative and 60 positive amounts. Every design includes leading and trailing negatives, isolated right- and left-aligned zero markers, signs beside a currency, parentheses, unsigned amounts, positive signs and a spaced negative. No intended owner is determined by a hidden rule. The full border and the printed legend identify the owner's cell and the placeholder convention.

The verifier counts 36 detached marks across lead_far, trail_far, lead_unit, trail_unit and plus_far. Twenty have a shorter horizontal character-box gap to an adjacent cell's digit than to their own nearest digit. Each design contributes five of those counterexamples. Positions follow the MuPDF character boxes. Ink side bearings affect visible spacing.

## Scoring

Supply the reader with the files in pdfs alone. The proof records hashes, exact body text objects, source font paths, ruled flags and padded cell strings. Recorded coordinates are in points from the page's upper left. Each truth target has a full cell and an inset text rectangle in left, top, right, bottom order. The comparison strings omit layout and grouping spaces. Currency tokens, sign locations, punctuation and order remain literal. The target role distinguishes amount, zero, placeholder and missing. A zero marker is a printed symbol in a dedicated cell. It cannot supply the sign for another value.

The paired grader is the orbitredo grader with panel locks and description updated. It reads complete before and after report directories containing one JSON named by each PDF stem. The JSON result includes per-target rows and per-reading source claims. Pair rows by design and zero-based index, stratifying by mode. The aggregate counts repeat each source five times. Report exact, unit-only omission, withheld and erroneous reads separately. Compare control intrusions and dash transfers as well as changes on amounts.

## Reproduction

Use Python 3.12.16, PyMuPDF 1.26.6, fontTools 4.61.1, pypdfium2 and pdftoppm 26.05.0. The proof lists font paths and SHA256 hashes relative to /usr/share/fonts/truetype. Set E to the panel directory. Generate the corpus in a fresh directory with assertions enabled.

```sh
python3 -B "$E/generate.py" corpus
python3 -B "$E/verify.py" corpus
python3 -B "$E/grade.py" BEFORE_DIR AFTER_DIR result.json
```

The grader expects the sealed truth.json, proof.json and pdfs beside its script. The verifier checks both inventory locks, all PDF and content hashes, actual literal Tj command payloads, physical ink and borders, character placement in MuPDF and PDFium, and grayscale raster hashes from both renderers. The authoring pass did not access any detector results. The generated cases deliberately concentrate difficult adjacency patterns. They cannot establish field prevalence.
