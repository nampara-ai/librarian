# Spanish-language financial table transfer panel

Four previously unused Colombian issuers contributed one PDF page each. Visual review yielded 119 fields, comprising 103 numeric values and 16 standalone dashes. Every choice used public originals, visual layout and fit for the punctuation challenge. The collector had reviewed results from a prior panel and did not see any detector output on these sources before lock. Source host names and full-report hashes returned no matches in a screen of 1,459 prior and concurrent metadata files, including earlier candidate lists.

| ID | Publisher | PDF page | Wide | Compact | Plain | Dashes | Sign gap in points |
| --- | --- | ---: | ---: | ---: | ---: | ---: | --- |
| n114 | Cámara de Comercio de Amazonas | 52 | 6 | 4 | 12 | 0 | 13.59 to 17.16 |
| n416 | Instituto de Estudios del Ministerio Público | 1 | 14 | 0 | 15 | 2 | 40.35 to 54.79 |
| n312 | FEMCA | 13 | 11 | 0 | 12 | 3 | 8.37 to 23.82 |
| n315 | COTAXI | 58 | 17 | 0 | 12 | 11 | 19.89 to 60.08 |

## Design and limits

The collector searched Spanish-language financial statements, including queries for variation columns, compared candidate previews and selected open comparative rows, a grid, staggered adjacent signs and repeated columns as stress cases. Visual transcriptions used enlarged crops with the surrounding rows visible. All 119 labels passed a separate check of the source character centers. The 82 distinct strings include repeated totals, paired balances and repeated dashes. Scores measure fields within these four pages. The same template may recur within a page, and every publisher is from the same country.

* The percentages on n114 have a percent sign in the column header. The six printed rates appear without inline units. Four have compact negative signs.
* The n416 bottom row prints a negative in each of its first two amount columns and an unsigned positive difference. Its other wide negatives are variation amounts.
* The n312 page includes a single ruled column of outflows and separate open variation tables. Commas group thousands here.
* The n315 page includes adjacent negative balances, nearby dash placeholders and one printed minus before a zero. The zero retains the printed sign when scored as a string. Of 48 wide negatives, 47 have nonzero magnitude.
* Gap ranges above measure horizontal distance between the original text boxes of the minus sign and first digit for the wide fields. Score the 16 standalone dashes separately as placeholders.

## Reproduction

Use Python 3.12 with PyMuPDF 1.26.6, Pillow, curl, and Poppler pdftoppm 26.05.0. From this directory run the following commands.

```sh
python prepare.py /tmp/nextreal-pairs
cmp proof.json /tmp/nextreal-pairs/proof.json
```

The script validates the pinned truth digest and the SHA-256 of each downloaded PDF. For offline use, preplace each full report in the output directory at cache/ID.pdf, replacing ID with its identifier. Each record in truth.json has a source URL, one-based page number, full-report hash and a list of targets. Rectangles use left, top, right and bottom in PDF points relative to the upper left of the source page. Strip whitespace, fold a Unicode minus to an ASCII hyphen, and retain punctuation in the amount string.

The recipe extracts the source page, verifies that its decoded page content survives isolation byte for byte, and checks 144 dpi RGB output with ICC disabled. Isolation shifted individual RGB channels by up to 4/255 on n114 and 2/255 on n312. Both other pages rendered exactly.

The damaged variants change ToUnicode mappings. Hyphens and minus signs map to V, commas to a caret and periods to an at sign. Parentheses map to L and M. The recipe edits existing maps and adds an explicit damaged WinAnsi map for applicable simple TrueType fonts that lack one. Five plain numeric strings have no affected character. The mapping damages 98 numeric fields plus 16 placeholders. Every original and damaged isolated pair rendered identically in MuPDF with color management both on and off, and independently in Poppler. The checks also validate the visible source labels against the changed mappings and compare other PDF objects and raw streams.

Tool versions and platforms may affect exact reproduction of the rendering digests.
