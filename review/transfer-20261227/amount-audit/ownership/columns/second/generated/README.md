# Dash and currency controls in repeated columns

Seed 288056092319. Six authored account statements each have 14 rows of four cells. All 336 targets retain their original text mappings. Three sheets use full rules. Three mark each column transition with a change of shade. The statements distinguish a lone hyphen denoting zero, a longer dash denoting no posting and a blank awaiting entry. The amount columns include both compact and widely separated currency and sign positions.

## Source layouts

| Design | Typeface | Currency | Numeric convention | Column cue |
| --- | --- | --- | --- | --- |
| Lakes | Carlito | USD | Comma groups and decimal point | Rules |
| Medien | Jost | EUR | Period groups and decimal comma | Shading |
| Trust | IBM Plex Sans | GBP | Comma groups and decimal point | Shading |
| Alps | DM Sans | CHF | Right apostrophe groups and decimal point | Rules |
| Market | Noto Sans | INR | Indian digit grouping and decimal point | Rules |
| Factory | Liberation Mono | EUR | Space groups and decimal comma | Shading |

The page shows a date or entry reference, followed by Billed, Adjustments and Settled. Dates and entry references contain punctuation such as slashes, periods and hyphens. The independent amounts exercise text extraction and placement. They carry no row-arithmetic guarantee.

## Targets

| Role | Count | Meaning |
| --- | ---: | --- |
| amount | 180 | Distinct numeric magnitudes, 90 positive and 90 negative |
| zero | 42 | A single ASCII hyphen occupying its own cell |
| placeholder | 18 | U+2013 or U+2014 occupying its own cell |
| missing | 12 | Blank cell |
| date | 42 | Posting date |
| reference | 42 | Entry identifier |

Eighteen zero markers immediately precede an unsigned amount near the next column boundary. Twelve immediately precede a negative amount with an encoded space before the currency. Six precede values where the currency comes before the negative sign. The other six end their rows.

The amount styles include 24 detached prefix negatives with separate sign, currency and digit objects. Another 18 have one encoded space between the leading minus and the currency. Six have a compact minus before the currency. The remaining negatives include parentheses, trailing signs, conventional leading negatives, separated bare signs and negatives following currency. The 36 positive aligned-currency controls share recurring currency positions. Row order varies across sheets. A border or shading transition marks every column boundary. All ownership labels have `ambiguous=false`.

## Evaluation

Provide PDFs alone for inference. The ordered `truth.json` targets contain `cell` and `rect` coordinates in points from the top-left corner as [left, top, right, bottom]. The first rectangle is the full allocation. The second tightly surrounds the printed text, with an inset allocation used for empty slots. Style distinguishes typography. Role provides the scoring group. `absent=true` identifies empty cells.

The comparison fields `amount` and `metadata` omit ASCII spaces and preserve all other printed characters, including currency, grouping punctuation, signs and parentheses. This convention also removes grouping spaces on Factory. The `parts` array under each proof design records the exact text including spaces and its drawn origin for every object.

Count complete correct amounts, wrong or partial amounts and withheld amounts separately. Report sign transfer from zero and placeholder cells explicitly. Check numeric intrusions on blanks, dates and identifiers independently. A secondary currency-insensitive measure can remove one exact currency token. Keep the literal score to expose lost signs or grouping. The deliberately concentrated controls do not estimate population error rates.

## Reproduction

Use Python 3.12.16, PyMuPDF 1.26.6 and pdftoppm 26.05.0. The proof records the exact TrueType sources and hashes relative to /usr/share/fonts/truetype. Set E to this directory and generate in a fresh scratch location with assertions enabled.

```sh
python3 -B "$E/generate.py" corpus
python3 -B "$E/verify.py" corpus
```

The verifier checks both inventory locks, all PDF and render hashes, source text, per-glyph containment and ink, role labels, numeric uniqueness, the number of immediate zero-to-plain adjacencies and physical rules or shade transitions. MuPDF and Poppler render at 144 dpi. Two independent builds matched byte for byte.
