# Independent Spanish financial statement panel

The panel contains 243 visually labeled fields from six previously unused Colombian issuers. Of 217 numeric positions, 39 have a detached minus, one has an adjacent minus and 177 are visibly unsigned. The remaining 26 are standalone dash placeholders. The printed fields contain 204 distinct strings. Each isolated page has a matching copy with damage injected into its ToUnicode mappings. A second run using cached full reports reproduced the proof byte for byte.

| ID | Issuer | PDF page | Layout | Wide | Compact | Unsigned | Dashes | Wide sign gap in points |
| --- | --- | ---: | --- | ---: | ---: | ---: | ---: | --- |
| f011 | Fundación CENSA | 1 | Balance sheet, two periods and change | 4 | 0 | 28 | 7 | 26.11 to 30.67 |
| f024 | Azul Pacífico IPS | 3 | Cash flows, single amount column | 6 | 0 | 13 | 0 | 17.39 to 31.43 |
| f105 | Fundación Universitaria de Ciencias de la Salud | 14 | Income by program, amount and rate changes | 8 | 0 | 52 | 3 | 28.78 to 45.73 |
| f131 | ESE Hospital San Juan de Dios, Santa Fe de Antioquia | 5 | Cash flows, paired annual balances | 14 | 1 | 31 | 6 | 18.16 to 50.20 |
| f305 | Centro Médico Crecer IPS | 39 | Administrative expenses, mixed separators and empty balances | 0 | 0 | 22 | 4 | |
| f315 | Alcaldía de Santa Marta | 47 | Public spending, ruled comparative rows | 7 | 0 | 31 | 6 | 21.89 to 37.63 |

## Selection and limits

An independent collector used fresh Spanish-language public searches across Latin American sources, including comparative statements, cash flow statements, equity changes and public reporting by hospitals and municipalities. Screening covered issuer domains, full-report hashes, candidate pages and visible spacing. The collector chose tables with detached signs and adjacent matching controls and one table dedicated to standalone dash controls beside positive decimal amounts. A screen of 1,692 earlier metadata files and the concurrent English panel found no selected host or full-report hash matches. This provides a bounded disjointness check against available metadata. The collector had reviewed earlier experiments. No detector code, decisions or predictions on these six reports informed collection, labeling or the lock.

Each label was transcribed from an enlarged page image, with surrounding columns and nearby rows checked. Gap distances measure the source text boxes from minus end to first digit start. The mask on f024 hides clipped portions of two row descriptions, detailed below. Visible group punctuation is retained. The two complete cash flow pages contribute 20 of the 39 detached negatives. The panel is a stress sample from one country and contains repeated totals and related rows. Report issuer-level counts and keep the two copies of a page paired in any comparison.

## Scoring and source discrepancies

The list in truth.json contains source URLs, SHA-256 hashes, one-based PDF page numbers and fields. Each isolated file contains page 1. Rectangles use PDF points from the top left in left, top, right and bottom order. For visual comparison use the amount field, strip whitespace and normalize the Unicode minus to ASCII hyphen. Preserve grouping punctuation, cents and signs. A dash label is a placeholder. Count these separately when assessing erroneous sign attachment. The f105 rate column is outside the labels.

Of 243 labels, 240 match the embedded source characters directly in their rectangles. Three discrepancies were retained in the lock. Their raw_in_rect fields encode the embedded characters. The recipe checks those exact raw strings and their transformed equivalents. The collector separately checked all three against MuPDF and Poppler renditions.

* The f024 targets at zero-based indices 4 and 7 have clipped description letters inside the amount rectangles. The left description ends at a clipping boundary of 436.32 points. The visible minus signs begin at 438.72 points. The two visible changes are -1,108,654,289 and -16,621,326. Embedded fragments include letters from cobrar and pagar. Both signs are part of the printed column.
* At zero-based index 55 on f105 both renderers show 180.220 on a dark subtotal band. The embedded text has a minus in invisible PDF rendering mode 3. The displayed 5.485.223 and 5.665.443 balances imply a negative change. The visual label preserves the unsigned ink. Flag this case separately for accounting interpretation. A model should receive no accounting safety credit for inferring a sign from the picture alone here.

The variation magnitudes on some other source rows differ from subtraction of the displayed rounded balances. These labels preserve printed magnitudes.

## Reproduction

The recipe uses Python 3.12, PyMuPDF 1.26.6, Pillow, curl and Poppler pdftoppm 26.05.0. In the directory with prepare.py, truth.json and proof.json, run the following commands.

```sh
python prepare.py /tmp/folio-replay
cmp proof.json /tmp/folio-replay/proof.json
```

For offline use, populate cache/ID.pdf under the destination with the original full reports for the six IDs before running. The script uses HTTPS for missing reports, checks the pinned truth and source hashes, isolates each page and writes the proof and both sets of PDFs. Different renderer versions or platforms can change the digests.

The fault maps a period to an at sign, a comma to a caret, minus and hyphen to V and parentheses to L and M. Existing ToUnicode destinations are modified. Eligible simple fonts without a map receive a WinAnsi-based map. The recipe checks all 243 changed embedded strings, unrelated objects and raw streams, and the source page content stream after isolation. At 144 dpi with color management disabled, five isolated original pages match their full source perfectly and f105 differs by at most 3/255 per channel. Every isolated original and damaged copy renders pixel-identically in both MuPDF color modes and independently in Poppler.

The publisher PDFs and visual crops are local evaluation inputs. Reproduce them from the public URLs using the pinned hashes.
