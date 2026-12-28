# Placeholder controls at column boundaries

These two Spanish-language reports test a specific sign error. A right-aligned placeholder in a mostly numeric column could be mistaken for a detached minus on the following amount. The reports were unused public candidates from the prior intervalreal search. They have distinct publishers and layouts and no earlier scores. The collector used enlarged page images and checked source text before seeing any predictions on these pages.

| ID | Publisher | Country | PDF page | Positive | Dashes | Dash immediately before a positive | Gap in points |
| --- | --- | --- | ---: | ---: | ---: | ---: | --- |
| b004 | Soquimich Comercial S.A. | Chile | 60 | 33 | 12 | 12 | 10.73 to 26.44 |
| b219 | Servicios Generales Suramericana S.A.S. | Colombia | 52 | 22 | 16 | 12 | 24.53 to 30.17 |

The 55 positive amounts and 28 standalone dashes provide 83 visual labels. Each of 24 adjacent pairs has a dash in its own column and a positive value in the next column. Four other labeled dashes precede another dash. Gaps measure the horizontal distance between the right edge of each dash text box and the left edge of the following digit box. Repeated amounts are expected in these tables.

* On the 2019 side of b004 the middle noncurrent column has 12 dashes followed by three numeric entries. The total at right matches the current value at left when the middle field is empty. The other rows show amounts in all three positions.
* On b219 fair-value levels and totals form separate columns. The 2025 and 2024 tables place dashes at the same alignment as positive entries in other rows. The total repeats the single populated level in several rows. The rectangles omit the first level with a separate currency symbol on the two overall total rows.
* Every evaluated amount is positive. Report sign insertions, unsigned recall and abstentions separately. The panel cannot measure recovery of genuine negatives.

## Reproduction

Use Python 3.12 with PyMuPDF 1.26.6, Pillow, curl and Poppler pdftoppm 26.05.0. Run in this directory.

```sh
python prepare.py /tmp/bookend-pairs
cmp proof.json /tmp/bookend-pairs/proof.json
```

For offline replay place the original full reports in the destination under cache/b004.pdf and cache/b219.pdf. The truth file holds the pinned full-report hashes, URLs, one-based page numbers, styles and printed strings. Strip whitespace, fold Unicode minus to hyphen and preserve original punctuation. Rectangle coordinates use top-left PDF points ordered left, top, right and bottom.

The mapping matches the preceding panel. The minus becomes V, the period an at sign, the comma a caret and parentheses L and M. The script changes existing ToUnicode destinations and attaches maps to simple WinAnsi fonts without an explicit map. It supports the Type 1 fonts on these pages and preserves the two WinAnsi ligature overrides at codes 30 and 31 in b004. A separate full-page check confirmed that MuPDF produced exactly the expected transformed text on both pages. Four plain digit strings are unchanged. All 51 other numeric fields and all 28 dashes change.

The script verifies page content streams after extraction, unrelated objects and streams after mapping, all labels and both 144 dpi renderings. Page isolation matches the source with color management disabled. Every isolated original and damaged pair renders identically under MuPDF with color management on and off and independently under Poppler. Poppler emits the same font weight warning on b004 in both arms. Tool versions may affect exact digests.
