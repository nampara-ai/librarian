# English accounting sign controls

Six new publishers supply 93 pages (5,380,941 bytes). The six source pages have 162 manually labeled main positions and 21 separate controls. The original page images and full PDFs stay local.

| ID | Source | PDF page | Main | Controls |
|---|---|---:|---:|---:|
| o007 | All Saints Church fund summary | 9 | 55 | 0 |
| o026 | Halton Catholic District School Board budget | 12 | 28 | 0 |
| o030 | Chardon Local Schools forecast | 45 | 11 | 0 |
| o036 | PEC balance sheet | 3 | 24 | 5 |
| o039 | AxessPointe sliding fees | 1 | 5 | 16 |
| o077 | Villa Monterey III budget comparison | 1 | 39 | 0 |

## Selection and labels

An annotator searched for budgets, statements, variance schedules and income tables. Screening used 127 HTTPS PDF links, known prior host and file hashes, a 2,600,000 byte download cap, 1 to 60 pages, numeric text and punctuation counts. The annotator chose upright English pages with repeated sign and currency positions, tight columns, dashes beside figures or separator ambiguity. A subsequent check against 453 local input metadata files and 1,390 PDFs in prior and concurrent panels found no matching hosts or exact file hashes. Template, audit firm and font reuse remain possible.

The annotator had seen failures on earlier documents. The annotator selected and transcribed this panel without inspecting the current detector, its code or any outcomes for these documents. Initial visual transcription used page renders at 1.5 pixels per PDF point. The annotator resolved transcription discrepancies with enlarged source crops, then checked all 183 labeled regions visually. Both PDF libraries independently reproduce each label. The design is purposive. Repeated figures and neighboring cells share layout decisions. These results cannot estimate deployment error rates.

Labels use one-based source PDF pages. The isolated pages are page one. Each `rect` is a nonoverlapping logical region around the complete printed value, using top-left page-local points in left, top, right, bottom order. These regions are hand measured. For unruled columns their boundaries are approximate. The strings preserve printed currency, punctuation and signs with whitespace removed. Compare characters from left to right in physical position order. PDF text order can place currency after the amount.

The 162 main positions contain 127 distinct strings. There are 90 unsigned values, 35 compact signed values, 12 wide signed values and 25 standalone dashes. Signed values include 24 parenthesized, 18 minus and 5 plus. Currency symbols occur in 59 main labels. A wide label requires a gap of at least six PDF points from a signed dollar prefix to the first digit. Parentheses next to the digits count as compact even when a separate dollar symbol lies to the left.

## Scoring guidance

* Keep `truth.json` and `controls.json` separate. Evaluate the 137 main amounts by exact text and ownership, including missing signs, currency, duplicated readings and foreign glyphs. Disclose any relaxed measure separately. Count abstentions. Each of the other 25 main regions contains a standalone placeholder. Check whether another reading claims it as a sign.
* The 16 `range` controls show income intervals. Both endpoints are nonnegative. One interval uses an en dash. The five `reference` controls show debt issue identifiers, positive denominations and maturity years. Their hyphens divide fields.
* For each control check whether any reading assigns a separator as a sign or fuses neighboring fields. A false sign includes a negative upper bound, negative denomination, negative year or trailing minus on a positive field. Evaluate actual sign glyph indices even if the output center falls outside the control. Count controls with a false assignment, abstentions and valid separate readings independently. A quiet control measures safety. It contributes no additional exact amount to the main score.
* For raw PDFium boxes `(l,b,r,t)`, subtract the visible page left from both x coordinates. Use `top - t` and `top - b` for y coordinates, where top is the upper PDF coordinate of the visible page. Output already flipped with page height should receive the translation in `proof.json` under `height_flipped_to_local_delta` exactly once. Page o026 has a nonzero origin. Page-local outputs need no adjustment.

## Reproduction

Run `python prepare.py work` from this directory with Python 3.12, curl, PyMuPDF 1.26.6, pypdfium2 5.13.0 (PDFium 153.0.7999.0) and Pillow. The script checks all three pinned input digests and fetches publisher bytes into `work/pdfs`. Offline users can preload the files under their manifest IDs. It verifies sizes, SHA-256 hashes and page counts, then selects the page into `work/original` while retaining the document catalog.

For each source and isolated page it checks MuPDF character centers, all positively overlapping nonspace PDFium glyphs, signed prefix gaps and disjoint target regions. It verifies identical decoded content and 144 dpi RGB pixels within each renderer across the source and isolated copy. The proof records both renderer hashes, the visible page box and the isolated file digest. Compare `work/proof.json` with the recorded proof. A clean redownload reproduced the proof byte-for-byte on this platform. Other renderer builds may produce different digests.
