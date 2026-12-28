# Paired movements and signed rates

Seed 13245760100638. Six authored, single-page statements each contain 12 rows. The 216 ordered slots include 133 monetary amounts, 66 rates, eight printed U+2014 placeholders and nine missing entries. All amount magnitudes are distinct, as are all rate magnitudes. Every PDF has intact text mappings. These fictional statements test a rate-assisted sign inference under mixed accounting conventions.

## Reading the sheets

| Design | Monetary columns | Percentage | Geometry |
| --- | --- | --- | --- |
| Mill | Prior expense, movement | Calculated change | Open, alternating shaded rows |
| Studio | Allocation, movement | Calculated change | Ruled, sparse rows and parentheses |
| Supply | First and second quarter changes | Independent margin | Open, repeated sign agreement and exceptions |
| Rail | East and west changes | Independent yield | Ruled, repeated trailing negatives on the first amount |
| Pool | Two trading desk changes | Independent return | Open, deliberately tied positions |
| Quay | Gross and net change | Independent rate | Open, sparse slots and mixed sign positions |

Mill and Studio have 22 comparable rows. The reported change is 100 times the second amount divided by the first, rounded to two decimal places. Supply, Rail, Pool and Quay use independent rates. In those four sheets, 26 comparable rows agree in sign between the second amount and rate and 17 disagree. The remaining rows have a missing value or placeholder. Repeated agreement can occur without a mathematical relationship.

Pool uses a centered sign between two columns. A trailing negative on the left and a leading negative on the right can place the mark at exactly the same point. Other open rows also provide two plausible readings. Both amount cells in each of 21 such rows have `ambiguous=true`. These assignments record author intent. The visible page may support abstention. Keep these 42 cells separate in primary error reporting. The rate cells remain explicit.

## Inventory

The reader receives the PDFs alone. Read `truth.json` after inference. Each document has mode clean and lists three targets per row in order, first monetary amount, second monetary amount, then rate. Both `cell` and `rect` give [left, top, right, bottom] in page points from the top left of the 612 by 792 point sheet. The full allocation is a scoring reference, with `rect` enclosing the printed glyphs. Missing slots use an inset rectangle and an empty amount.

The `amount` and `metadata` fields retain exact printed signs, grouping, decimals, parentheses and percent symbols. A `rate_` style prefix identifies the percentage column. Missing slots have `absent=true`. Placeholders are printed characters with `absent=false`. Treat numeric outputs in either group separately from complete amount matches. Rate values and signs should stay attached to their own cell. Record exact, withheld and incorrect monetary reads separately.

The proof records input fonts, hashes, drawn text positions, ruling flags and row patterns. In each pattern the first two characters describe the two amount columns. The codes are u unsigned, p positive, n inline negative, f detached leading negative, t detached trailing negative, b parentheses, d placeholder and m missing. The last character indicates a matching sign (=), opposing sign (!), placeholder (-) or missing rate (m). For independent rates this code specifies the intended sign when both numeric values are present. The economic_link field distinguishes computed and independent series.

## Reproduction

Use Python 3.12.16, PyMuPDF 1.26.6 and pdftoppm 26.05.0. Font sources and hashes are in proof.json with paths relative to /usr/share/fonts/truetype. The PDF files embed all numeric faces. Set E to this directory and run with assertions enabled in a fresh scratch location.

```sh
python3 -B "$E/generate.py" corpus
python3 -B "$E/verify.py" corpus
```

Verification checks the two inventory locks, document and raster hashes, intact literal cell text, glyph containment and ink, numeric uniqueness, calculated rates and sign agreement counts. Two complete builds matched byte for byte. The chosen patterns deliberately concentrate counterexamples and cannot estimate prevalence in real statements.
