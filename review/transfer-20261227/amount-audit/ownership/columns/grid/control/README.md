# Intact English financial reports

Seven public publishers supply 136 source pages and 3,530,954 bytes. The seven selected pages have 243 main labels and 12 separate controls.

| ID | Source and one-based PDF page | Main | Controls |
|---|---|---:|---:|
| k008 | Saint Francis Foundation endowments, 22 | 32 | 0 |
| k009 | Sarah's Circle and Affiliates investment notes, 19 | 46 | 0 |
| k027 | North Lake Tahoe Marketing Cooperative balance sheet comparison, 27 | 33 | 7 |
| k035 | Saddleridge Property Owners Association monthly results, 4 | 45 | 0 |
| k047 | New Riegel Local Schools forecast assumptions, 6 | 5 | 5 |
| k108 | DeKalb Preparatory Academy revenue analysis, 2 | 55 | 0 |
| k190 | German Village Society budget variance, 13 | 27 | 0 |

## Selection and verification

An annotator familiar with previous errors selected fresh English layouts without access to the new detector or its predictions. Web searches produced 192 PDF links. Screening used HTTPS, a 2,400,000 byte cap per download, one to 60 pages, upright text, numeric and punctuation counts and visual review. A screen across 794 historical and concurrent input metadata files and 1,561 PDF files found zero known matching source hosts or exact file hashes. Fonts, accounting software and audit conventions may recur. Reports include forecast prose and tables in meeting packets.

The annotator transcribed rendered pages at 1.5 pixels per point, enlarging dense tables and resolving discrepancies on source crops. The annotator reviewed every label on enlarged crops. Rectangles are disjoint approximate logical regions in top-left page-local PDF points, ordered left, top, right, bottom. Labels preserve printed symbols and punctuation in physical left-to-right order, dropping whitespace. The recipe checks MuPDF character centers and every overlapping nonspace PDFium glyph box. It requires full containment of those glyph boxes and checks page bounds.

## Scoring

Evaluate 186 monetary figures including 143 unsigned, 41 compact negatives and two wide negatives. There are 22 parenthesized negatives and 21 minus signs, with 14 before a dollar, four after a dollar and three without currency. A wide signed dollar prefix requires at least six points between the dollar and the first digit. Both wide cases share one row on k190 and have 9.28 point gaps in MuPDF. On k108 a dollar precedes its attached minus and digits by 20.54 to 25.64 points. These signs count as compact. The dollar can also sit far from a parenthesized negative. The 243 main positions have 151 distinct strings. Repeated rows, clustered examples and targeted selection limit generalization.

Check all 57 dash placeholders, including 30 printed with a dollar, for assignment to other amounts. Examine sign indices across borders even if the reading center is elsewhere. Keep the seven hyphenated account references and five forecast ranges in controls.json separate. Each separator marks a boundary. The five ranges have nonnegative endpoints. Report false sign assignments, fusions, retained separate fields and abstentions. Keep omissions visible.

Use the page box in proof.json for PDFium coordinates. For raw x subtract the visible left and for raw y subtract y from the visible top. Apply height_flipped_to_local_delta exactly once to raw x with page-height-flipped y. Pages k035 and k190 have nonzero translations. Page-local outputs already match the labels.

## Reproduction

Run `python prepare.py work` with Python 3.12, curl, PyMuPDF 1.26.6, pypdfium2 5.13.0 and Pillow. The script pins input hashes, downloads the original reports under `work/pdfs`, verifies hashes, sizes and page counts and isolates each labeled page under `work/original`. Offline users can preload the publisher files by ID. Each isolated PDF has one page at page one. Both renderers must reproduce their respective source pixels at 144 dpi. The decoded page streams must match. Compare `work/proof.json` with the pinned proof. A redownload reproduced the proof byte for byte on this platform. Renderer upgrades can change hashes. Keep PDFs and images local.
