# When two unavailable amounts alternate with two positive amounts

Five U.S. issuers supply 81 rows in six complete tables. The 509 monetary slots contain 360 positives, 13 parenthesized negatives and 136 placeholders. Five placeholders include a printed dollar sign. A further 16 controls cover headcounts, date or page references and row labels. Every page retains the surrounding print.

| Key | Issuer and PDF page | Rows | Positive | Negative | Dashes | References |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| w101 | Tu Nidito Children and Family Services, p. 27 | 8 | 23 | 8 | 9 | 2 |
| w125 | Miami Bayside Foundation, p. 9 | 14 | 40 | 0 | 16 | 1 |
| w126 | Central Florida Zoological Society, p. 9 | 19 | 133 | 0 | 38 | 1 |
| w127 | Manhattan Charter Schools, p. 21 | 21 | 107 | 0 | 40 | 7 |
| w128 | Equality New Mexico and Equality New Mexico Foundation, p. 17 | 19 | 57 | 5 | 33 | 5 |

## Primary check

An alternating run occupies four consecutive monetary columns on a single printed row. Its slots contain a dash, a positive, a dash and a positive. Every such run here has another row below it with numeric amounts in both of the supposed sign columns. Score the sign and coverage on **all 36 positives in these 18 runs**, including any missing readings. An unanswered position earns no recovery. Five variables worth reporting separately are missing fields, changed signs, lost units, cross-column claims and exact strings. Also report newly admitted and lost readings over the entire page. There are 69 positive slots immediately following a placeholder, including the 36.

The following are the zero-based positive slot addresses in each document's targets array. They were selected from the printed rows before seeing any predictions.

* w125 has 25, 27, 29, 31.
* w126 has 104, 106, 122, 124, 149, 151, 158, 160.
* w127 has 45, 47, 52, 54, 136, 138.
* w128 has 6, 8, 11, 13, 16, 18, 21, 23, 26, 28, 36, 38, 51, 53, 71, 73, 81, 83.

Miami's management fees and business fee registration sit between ordinary expenses. Central Florida's support columns carry repeated amounts beside dashes. Manhattan's headcount column has its own dash and ends after four rows. Equality's two entity balances, eliminations, consolidated balance and prior-year total continue across three accounting sections. Tu Nidito has two separately headed tables for successive periods at nearly identical positions. It supplies a stacked-table control. No example tests a true detached negative. The negative controls use accounting parentheses. All files are intact, with no introduced mapping defects.

## Selection and verification

Public searches targeted U.S. nonprofit financial statements, changes in assets and expense schedules. Page discovery used native word geometry to find alternating dashes and figures. The transcriber knew the failure hypothesis and selected for exposure. No reader predictions were available during selection, labeling or verification. A literal search of source digests, URLs, hosts and organization names in review and tools/bench found no matches across nine checked refs, including Kepler at 359ffd5, main at fda0277, Brunel, the ledger, Galileo, both Claude branches, Gutenberg and Bob Ross. This screen cannot exclude prior exposure through unknown copies. The sample deliberately concentrates sparse columns. Half of the alternating rows come from one issuer. Layouts and values repeat.

The transcriber used Poppler renders, manually recorded amounts, checked them against both MuPDF and PDFium text geometry and inspected discrepancies at higher magnification. Rectangles use point coordinates from the top left. Truth strings strip whitespace and keep the original punctuation and dollar marks. The verifier rejects clipped PDFium character boxes, mismatched strings and overlapping targets. All 202 integer balance checks ran. Two residuals in Tu Nidito share the same printed discrepancy. The first 2023 row adds to 118,553 while the source prints 118,555. The ending figures consequently sum to two dollars above the printed total. Labels preserve the source. Dashes contribute zero to arithmetic checks alone.

## Reproduction

From this directory run `python3 -B prepare.py OUT` using Python 3.12, PyMuPDF 1.26.6, pypdfium2 5.13.0, Pillow and curl. For offline replay supply OUT/pdfs from the manifest. Use a fresh output directory. Compare OUT/proof.json with proof.json. A second download and independent preparation matched exactly. All five isolated pages retain the decoded content and match their source render hashes at 144 dpi with both MuPDF and PDFium. Use OUT/original for the control arm. Sources and raw outputs stay local. The full reports span 125 pages.
