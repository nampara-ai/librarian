# Intact financial page controls

These four public reports span 66 pages. One complete financial table page from each supplies 99 rows, 303 monetary values and 93 percentages. The main labels include 53 printed dashes and nine genuinely blank fields. The separate controls cover 80 nonamount references.

| Key | Publisher and source PDF page | Rows | Money | Rates | Dashes | Blank | References |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| v002 | Clackamas 800 Radio Group, budget against actuals, page 8 | 40 | 118 | 39 | 0 | 3 | 37 |
| v008 | Live and Learn Program, statement of activities, page 6 | 22 | 50 | 0 | 16 | 0 | 1 |
| v026 | Huffman Independent School District, food service, page 3 | 18 | 47 | 24 | 11 | 6 | 14 |
| v027 | Columbus City Schools, expenditures and balances, page 23 | 19 | 88 | 30 | 26 | 0 | 28 |

## Selection and labeling

I searched public issuer reports for adjacent columns containing hyphens, negative figures, account identifiers and rates. I knew earlier results. I selected the pages without seeing any candidate output or reader code. I checked the four publisher hashes and URLs for literal matches in prior review files across Kepler, main, Brunel, Finance and the Studio inspection branch. No matches appeared. Similar templates may recur.

The page numbers in the manifest count from one. Every data row including subtotals is marked across its displayed value columns. In v026, revenue, expenditure and balance rows use different column counts. In v027, the eight N/A cells are separate reference controls. The monetary values include 28 leading minuses and 22 parenthesized negatives. Thirteen percentages have a leading minus. All monetary negative signs are compact. This panel tests confusable neighbors and preservation. The percentages are numeric targets with a printed percent sign. Filter by that final character to report them separately.

The references include 36 hyphenated accounts beside real negative variances, a GASB reference, the page marker -4-, budget and function codes, a heading with a dash before 83%, a fiscal-year range, and the addition of two account codes. Score any sign assignment from those areas. A reference may yield separate unsigned pieces. Keep the original monetary numbers, units, leading and trailing punctuation and blank flags intact.

## Verification

I placed column boundaries in page coordinates, set row intervals around grouped printed positions and read glyphs from left to right. I visually checked the labels against the rendered pages. Both MuPDF character centers and fully contained PDFium glyphs reproduce each label after removing whitespace. Rectangles use local displayed points from the top left. For v027 the page origin differs from zero. Transform a PDFium point with x minus the page left and page top minus y, using the recorded bounding box.

There are 111 arithmetic checks in Decimal. The 39 populated Clackamas differences and 22 Live and Learn sums agree exactly. Of 12 Huffman checks, the expense detail by object totals 1,732,437 and the printed total is 1,732,438. Of 38 Columbus differences in thousands, seven differ by one displayed unit. The verifier allows those rounding magnitudes. Labels always keep the printed values. Arithmetic uses zero for empty positions solely for the consistency checks.

## Replay

Run `python3 -B prepare.py work` with curl, Python 3.12, PyMuPDF 1.26.6, pypdfium2 5.13.0 and Pillow. For offline use, populate work/pdfs from the manifest first. Each isolated page is page one in work/original. The manifest specifies single-page insertion for v026 because saving a selection produced cross-reference warnings. The other pages use selection. All four retain their decoded content streams and their original pixel hashes in both MuPDF and PDFium at 144 dpi. A separate Poppler render comparison also matched. Tool versions can affect byte and render hashes. Keep the reports and images local.
