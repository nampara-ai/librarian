# Uneven grids and partial dividers

Seed 43105721994752. Five source pages place 100 entries in 84 fully ruled cells, 12 partially ruled cells and four open allocations. Seven character-map variants per page yield 35 PDFs and 700 observations. The 95 numeric magnitudes are distinct across this panel and disjoint from five earlier panels. One standalone dash appears on each source page.

## Layouts

| Design | Typeface and encoding | Decimal | Structure |
| --- | --- | --- | --- |
| Salt | Noto Serif, indexed | point | Ten separated rows with shifting seams, changing margins and two extra outer outlines |
| Permit | DejaVu Sans Condensed, identity | comma | Four columns, unequal stroke weights, compact rows and one tall row with contrasting vertical offsets |
| Books | Liberation Serif, simple | point | Four ordinary columns, alternating with two double-width columns |
| Theatre | Liberation Sans, indexed | comma | Two parallel blocks whose row spans start and end at different heights |
| Forest | Noto Sans Mono, identity | point | Ten separate pairs with complete, partial or absent rules |

Ruled cell widths run from 104.5 to 256.5 points, heights from 16 to 110 points and stroke widths from 0.24 to 1.66 points. Font sizes run from 7.6 to 14.25 points. Eight complete cells span columns. Another eight span rows. All target interiors are disjoint. Each cell holds one entry.

In `truth.json`, each target records its intended printed `amount`, mapped `metadata` with spaces stripped, tight `rect`, allocated `cell` and `style`. Rectangles use [left, top, right, bottom] in points from the top left of a 540 by 720 point page. For stroked sides coordinates follow the stroke centerlines. On Salt the inner grid defines the target cells. Forest allocations record intended ownership even where a visible edge is absent.

The arrays under `proof.json` at `designs[design]` follow target order.

* `ruled[i]` is true when four complete edges exist.
* `side_fraction[i]` records the drawn proportion of each edge in left, top, right, bottom order. Some Forest entries have only a quarter or half of the center divider. A vector of four zeros means an open cell. A partial cell has coverage on at least one side and incomplete coverage on at least one side.
* `merged[i]` identifies a span as rows, columns or none.
* `baseline[i]` gives the text baseline in points from the page top. Neighbors at indices 2r and 2r+1 form a pair. Within the 42 fully ruled pairs, 28 share a baseline and 14 have staggered baselines. Across all 50 pairs, 16 have nonzero offsets of 1 to 63 points.
* `size`, `weight`, `split` and `shifts` give the font size, face index, choice of separate text objects at nonzero shifts, and extra advances after individual glyphs in thousandths of an em.

## Sign placement

| Style | Fully ruled | Partial | Open | Total |
| --- | ---: | ---: | ---: | ---: |
| wide | 38 | 5 | 2 | 45 |
| compact | 26 | 3 | 1 | 30 |
| plain | 16 | 3 | 1 | 20 |
| dash | 4 | 1 | 0 | 5 |

Wide entries detach one leading sign, trailing minus or parenthesis by 1.228 to 3.225 em. Compact entries use adjustments up to 0.268 em. Plain amounts and isolated dashes have zero shift. Twenty wide entries use separate text objects and 25 use in-stream spacing.

The verifier tests horizontal character-box gaps in clean controls. It checks neighboring cells sharing a vertical edge and the same top and bottom coordinates. In 41 wide cases a digit across the seam is horizontally closer to the mark than any of its own digits. These comprise 34 fully ruled, five partial and two open cases. Of those, 23 fully ruled, four partial and two open cases have aligned baselines. Vertical distance affects visual ambiguity on staggered rows. These counts describe authored geometry.

## Scoring and evidence

Supply the reader with the PDFs alone. Use the inventory after inference. Report the edge tolerance in points. Score all four sides on the 84 complete cells. Stratify partial and open allocations separately, since missing borders and varying whitespace can leave ownership ambiguous. The 700 observations repeat 100 source entries. Layout, font, encoding and formatting vary together, limiting inference about real-world error rates and causal effects.

Within each design all seven arms share rendered ink, fonts and drawing commands. The number of mapped amounts differing from print is 0 clean, 95 comma/period swaps, 80 sign substitutions, 100 erasures, 100 exchanges of separators and signs, 90 face-specific substitutions and 100 combined digit and punctuation shifts. Total 565 altered and 135 preserved.

Generation checks word extraction in MuPDF and Poppler, digit ink at 144 dpi and 250 source punctuation marks at 288 dpi. Verification checks inventory, document and page-stream hashes, both engines' 144 dpi render hashes, the union of collinear strokes along each side, absence of interior dividers, merged cells, character positions and baselines, mapped text and consistency across variants. Two full builds matched byte for byte.

## Reproduction

Use Python 3.12.16 with assertions enabled, PyMuPDF 1.26.6, fontTools 4.61.1, pdftoppm 26.05.0 and pdftotext 25.03.0. Supply the exact TrueType sources listed in proof.json under /usr/share/fonts/truetype. Set E to this panel directory and WRITER to digit-audit/synthetic/generate.py with SHA256 df3625f89c1554356ce9ac968680d9bf32f68620ea2f4c7952a3828a421a441e. Use a fresh output directory.

```sh
python3 -B "$E/generate.py" "$WRITER" corpus
python3 -B "$E/verify.py" corpus
```

Additional positional arguments to the verifier can name earlier directories with truth.json and proof.json. The verifier compares numeric magnitudes after applying the decimal conventions of each design. This check passed against signblind, signextra, signlast, ownersynth and ownermatrix.
