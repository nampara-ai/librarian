# Four-sided cell ownership

Seed 398751802146480. Five fresh designs place 100 source entries in 80 ruled cells and 20 open allocations. Seven matched character-map variants per page yield 35 PDFs and 700 observations. The 95 numeric magnitudes are distinct across the panel and disjoint from the prior four panels. Each page also has one standalone dash.

## Physical layouts

| Design | Font and encoding | Decimal | Source layout |
| --- | --- | --- | --- |
| Grain | Liberation Mono, simple | point | Ten pairs in a thin-line grid with varying row heights and shifted baselines |
| Loom | DM Sans, indexed | comma | Five tightly spaced rows of four under thick grid strokes |
| Relief | DejaVu Serif, identity | point | Four rows of four and two rows of two, with four cells spanning two columns |
| Station | Noto Sans, indexed | point | Four columns, with four cells spanning two rows at opposite corners |
| Camera | Raleway, identity | comma | Ten open pairs without borders |

Ruled widths span 102 to 244 points, heights 19 to 90 points and stroke widths 0.28 to 1.45 points. The grain and loom designs draw line segments. Relief and station stroke rectangles. Right, left and center alignment vary, including paired values aligned toward a shared boundary. Font sizes range from 8.3 to 15.25 points.

Each `truth.json` target records its printed `amount`, mapped `metadata` with spaces stripped, `style`, tight `rect` and full `cell`. Both boxes use [left, top, right, bottom] in points from the top left of a 540 by 720 point page. Cell interiors are disjoint. In `proof.json`, each design stores aligned arrays of `ruled`, `merged`, `size`, `weight`, `shifts` and `split` for the target indices. The merged field takes values rows, columns and none. Each merged entry owns its full spanning rectangle and holds one value.

Measure each predicted edge against the corresponding border centerline in the 80 ruled cells. Report the tolerance and count a complete box only when all four edges match. The camera allocations describe intended ownership in open whitespace. Several open rows can admit multiple plausible readings. Keep the open group separate in border reporting. The inventory belongs to the scorer. Supply the reader with PDFs alone.

## Sign geometry

| Style | Ruled | Open | Source placements |
| --- | ---: | ---: | ---: |
| wide | 36 | 9 | 45 |
| compact | 24 | 6 | 30 |
| plain | 16 | 4 | 20 |
| dash | 4 | 1 | 5 |

Each design has leading negatives, trailing negatives, explicit positives and parentheses. Each shift gives the extra advance after that character in thousandths of an em. A wide amount has one mark detached by 1.215 to 2.831 em. Compact entries use adjustments up to 0.288 em. Unsigned entries and standalone dashes have zero adjustment. The split flag denotes the use of distinct text objects at nonzero shifts. Of the 45 wide entries, 26 use separate objects and 19 use in-stream spacing.

The verifier compares the horizontal gaps between the detached mark's character box and digit boxes in clean source cells. It tests neighbors sharing a vertical edge and the same top and bottom coordinates. In 21 ruled and 7 open placements an adjacent digit lies closer than any digit of the mark's own entry. Counts by design are grain 5, loom 5, relief 5, station 6 and camera 7. Glyph side bearings can affect visible gaps. The counts describe source geometry.

## Evidence and scope

The number of entries whose mapped text differs from print is 0 clean, 95 comma/period swaps, 80 sign substitutions, 100 punctuation erasures, 100 exchanges between separators and signs, 92 face-specific substitutions and 100 combined digit and punctuation shifts. The total is 567 altered and 133 preserved. Within each design the page drawing stream, fonts and rendered images are constant across variants.

Generation checks both engines' word extraction, digit ink at 144 dpi and 247 source punctuation marks at 288 dpi. Verification checks both inventory locks, document and stream hashes, MuPDF and Poppler 144 dpi render hashes, declared border coverage, absence of interior divider strokes, row and column spans, glyph containment, character positions, mappings and target consistency. Two full builds matched byte for byte. The shared writer, repeated pages and jointly varying layouts, fonts and ruling limit inference about real document error rates and causal effects.

## Reproduction

Use Python 3.12.16 with assertions enabled, PyMuPDF 1.26.6, fontTools 4.61.1, pdftoppm 26.05.0 and pdftotext 25.03.0. Use the exact TrueType sources and hashes listed in the proof under /usr/share/fonts/truetype. Set E to this directory and WRITER to digit-audit/synthetic/generate.py with SHA256 df3625f89c1554356ce9ac968680d9bf32f68620ea2f4c7952a3828a421a441e. Use a fresh output directory.

```sh
python3 -B "$E/generate.py" "$WRITER" corpus
python3 -B "$E/verify.py" corpus
```

Additional positional arguments to the verifier name previous panel directories with truth.json and proof.json. The verifier compares absolute values after applying the decimal conventions of each design. This check passed against signblind, signextra, signlast and ownersynth.
