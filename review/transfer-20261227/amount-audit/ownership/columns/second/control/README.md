# English placeholder and currency transfer panel

Four new issuers contribute 67 pages (1,304,664 bytes). We labeled 88 positions on four pages. The 52 distinct strings include repeated amounts and recurring placeholder patterns.

| ID | Issuer and page | Labeled positions |
|---|---|---:|
| e045 | French Quarter Management District, 15 | 18 |
| e055 | Occidental Arts & Ecology Center, 8 | 36 |
| e056 | Creative Capital Foundation, 6 | 24 |
| e143 | Basecamp Shops & Residences Association, 1 | 10 |

## Protocol

The annotator knew the previous transfer results and selected new hosts to test adjacent columns with standalone dashes, contrasting signed amounts and spaced currency. The annotator did not inspect the new detector or its outcomes. Searches produced 149 PDF links. Screening used HTTPS, a 1,550,000 byte download limit, 1 to 60 pages, numeric text, currency and sign counts, and a visual review of candidate layouts. A candidate with a restricted distribution notice was removed before the lock. A host and exact file hash screen against 574 prior and concurrent input metadata files and 1,467 PDF files found no overlap. Fonts and layout templates may recur.

The annotator read source page renders at 1.5 pixels per PDF point and independently reviewed enlarged crops of every label. Both PDF libraries also cross-checked each transcription. Rectangles give approximate logical regions in top-left page-local PDF points. Their coordinates follow left, top, right, bottom order. Compare nonspace characters by increasing physical x position, including all currency and punctuation.

There are 53 unsigned numbers, 13 signed numbers and 22 placeholders. Four placeholders include a printed dollar. Check all 22 for sign assignment to neighboring amounts, including any assignment outside a placeholder's rectangle. Score the 66 numeric targets separately. In e143 the dollar sits 11.54 points left of a parenthesized negative. The parentheses touch the digits, so the prior sign convention classifies it as compact. The other printed negatives include a minus after a dollar. This panel has no widely separated minus prefix and cannot establish performance on that pattern. The separate controls array is empty for compatibility with the prior recipe.

## Reproduction

Run `python prepare.py work` with Python 3.12, curl, PyMuPDF 1.26.6, pypdfium2 5.13.0 and Pillow. The script checks the pinned inputs, fetches the reports under `work/pdfs`, verifies hashes and page counts, then selects each source page under `work/original`. Source page numbers start at one. Isolated pages are page one. For offline replay preload the manifest files in `work/pdfs`.

The recipe checks MuPDF text centers, all positively overlapping nonspace PDFium glyph boxes and disjoint label regions. Each rendering engine must reproduce its source's 144 dpi RGB pixels on the isolated page. The check also covers decoded content streams. A clean download reproduced `proof.json` byte for byte. Version or renderer changes may affect proof hashes. Keep PDFs and page images local.
