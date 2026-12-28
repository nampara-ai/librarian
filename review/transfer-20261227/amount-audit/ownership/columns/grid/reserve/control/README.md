# English reserve statements

Three public issuers supply 75 pages and 1,386,882 bytes. This panel covers all four value columns on 62 consecutive financial rows across three pages. The headings span multiple columns. Some line items wrap and others end near the first value.

| ID | Source and one-based PDF page | Rows | Amounts | Dashes |
|---|---|---:|---:|---:|
| r009 | Trinity College statement of activities, 7 | 30 | 76 | 44 |
| r024 | Lions District 2-S2 fund balances and net income, 5 | 19 | 76 | 0 |
| r043 | CATCH Global Foundation donor restrictions, 20 | 13 | 42 | 10 |

## Sampling and review

The annotator knew prior transfer results and selected the new pages without inspecting detector output for these documents. Searches supplied 56 HTTPS PDF candidates. Screening used a 2,000,000 byte limit, one to 60 pages, upright numeric text and visual inspection. A screen against 804 historical and concurrent input metadata files and 1,575 PDFs found zero known corresponding issuer domains or exact file hashes. Audit layouts, software and fonts may recur. Repeated figures and shared row structures limit generalization.

All 248 main labels and three separate reference controls were transcribed from page renders and checked on enlarged source crops. Each label is a disjoint approximate cell in page-local PDF points, ordered left, top, right, bottom. Text retains signs, currency and punctuation in physical left-to-right order without whitespace. Both MuPDF character centers and all positively overlapping nonspace PDFium glyphs must reproduce the label. The script also requires full containment of the latter glyphs within the region.

As an independent check of signs and decimals, all 62 horizontal sums agree exactly in decimal arithmetic. For Trinity and CATCH the first three columns sum to the fourth. For Lions, opening balance plus net income equals total equity in column three. The final Lions column includes liabilities. Treating placeholders as zero for this cross-check leaves their printed labels intact. These identities serve transcription review and never supply missing detector readings.

## Scoring

The main set has 139 distinct strings. Evaluate 194 monetary amounts including 154 unsigned, 29 parenthesized and 11 with a leading minus. All signs are compact. Four negative values have a dollar before parentheses. This sample lacks explicit plus signs and wide minus prefixes. Score exact text and ownership and report omissions.

Check all 54 dash placeholders including two with a dollar for sign transfers across cell borders. The three separate reference controls show the district identifier 2-S2 in a heading and two line names. Its hyphens are separators. Check any assignment to a reading even if the reading center falls outside the control. Silent controls count toward safety.

## Reproduction

Use `python prepare.py work` with Python 3.12, curl, PyMuPDF 1.26.6, pypdfium2 5.13.0 and Pillow. The script pins the manifest and annotations, verifies source bytes, page counts and hashes, and isolates each selected page as page one. Offline users may preload the manifest files under `work/pdfs`. Isolated pages go in `work/original`. Both PDF engines must reproduce their respective 144 dpi source renders and the decoded content streams must match. The three page origins require zero translation. A second download reproduced the recorded proof byte for byte. Versions may affect render hashes. Keep PDFs and page images local.
