# Which entry owns the sign?

Seed 275508599610394581. Five new designs each contain 20 authored cells. The seven metadata variants of each design share its layout and ink. That gives 100 distinct source placements and 700 observations across 35 PDFs. The 95 numbers have distinct absolute values. Five additional cells each hold a standalone dash.

## Source geometry

| Design | Type | Decimal | Allocation |
| --- | --- | --- | --- |
| Clinic | Carlito, indexed | point | Five rows of four in a continuous grid |
| Museum | Jost, identity | comma | Ten open pairs |
| Port | Lora, simple | point | Two staggered blocks of five pairs, alternating boxes |
| Paper | Manrope, indexed | comma | Four open rows of five |
| Orchard | Eczar, identity | point | Four rows of three and four of two in separate grids |

Each target in `truth.json` has the intended printed `amount`, the mapped `metadata` with spaces stripped, a tight `rect`, the full allocated `cell` and a `style`. Coordinates are [left, top, right, bottom] in points from the top left of a 540 by 720 point page. Cells may share a boundary. Their interiors are disjoint. Ordered arrays in `proof.json` under `designs[design]` align with the target indices. The `ruled` flag records four stroked edges. Open cells record the author's allocation even where visual ownership is ambiguous. Score the reader from the PDFs before consulting the inventory.

| Style | Ruled | Open | Source placements |
| --- | ---: | ---: | ---: |
| wide | 18 | 17 | 35 |
| compact | 19 | 16 | 35 |
| plain | 11 | 14 | 25 |
| dash | 2 | 3 | 5 |

Each design includes leading negatives, trailing negatives, explicit positives and parentheses. The `shifts` array gives extra advance after each character in thousandths of an em. Wide entries detach one sign or parenthesis by 1.196 to 3.296 em. Compact entries use 0 to 0.357 em. Plain numbers and isolated dashes have zero adjustment. Size ranges from 8.85 to 15.5 points. The `split` flag records the use of separate text objects at nonzero shifts. Nineteen wide cases use separate objects and sixteen use in-stream positioning.

On the clean controls, 30 of 35 wide marks sit closer to a digit of an adjacent cell than to any digit in their own cell. Sixteen are ruled and fourteen are open. The verifier measures horizontal edge gaps between MuPDF character boxes for cells sharing a vertical side and the same row span. Ink side bearings can affect visual gaps. The count describes geometry and makes no prediction about reader errors.

## Matched arms and checks

| Arm | Change to the character map | Altered entries per 100 |
| --- | --- | ---: |
| clean | Original mapping | 0 |
| swap | Comma and period exchange | 95 |
| sign | Plus and minus exchange, parentheses become brackets | 75 |
| erased | Punctuation and signs become spaces | 100 |
| intrusion | Locale separators and signs exchange roles | 100 |
| different | Face-specific separator swaps or sign substitutions | 87 |
| shift | Digit, sign and separator substitutions | 100 |

There are 557 altered and 143 preserved observations. The proof records exact substitutions, font and page hashes, 238 clean punctuation ink checks and paired render evidence. Generation checks word extraction through MuPDF and Poppler, digit ink at 144 dpi and punctuation ink at 288 dpi. Verification checks both inventory hashes, all PDF and page hashes, both renderers at 144 dpi, every declared border against line or rectangle strokes, cell containment of extracted glyph boxes, advances, mapped characters and target consistency across all arms.

These authored cases use one PDF writer, synthetic values and five layout families. Styles repeat across variants. Font, ruling, formatting and page structure vary together. Extracting population error rates or a causal effect of borders would require additional sampling and matched layout contrasts.

## Reproduction

Use Python 3.12.16 with assertions enabled, PyMuPDF 1.26.6, fontTools 4.61.1, pdftoppm 26.05.0 and pdftotext 25.03.0. Use the exact TrueType files listed in the proof under /usr/share/fonts/truetype. Set E to this directory and WRITER to digit-audit/synthetic/generate.py with SHA256 df3625f89c1554356ce9ac968680d9bf32f68620ea2f4c7952a3828a421a441e. Use a fresh output directory.

```sh
python3 -B "$E/generate.py" "$WRITER" corpus
python3 -B "$E/verify.py" corpus
```

Additional positional arguments to the verifier can reference prior panel directories containing truth.json and proof.json. It checks disjoint numeric magnitudes after accounting for each design's decimal convention. This check passed against signblind, signextra and signlast. Two independent builds on the stated environment matched byte for byte.
