# Paired sign and placeholder challenge

Two independent Colombian reports provide 42 numeric labels and 20 standalone dash controls. Each report has a distinct layout and a previously unused publisher. A search for Spanish-language financial reports preceded the review of enlarged page crops and source text cross-checks. A screen of 1,548 metadata files found no matching source hosts or full-report hashes in the earlier collections. The collector knew the prior panel results and had no predictions for the two new reports when labeling.

| ID | Source | PDF page | Wide | Plain | Dash |
| --- | --- | ---: | ---: | ---: | ---: |
| i410 | Unidad de Planificación Rural Agropecuaria, Colombia | 1 | 7 | 20 | 9 |
| i501 | TC 2000 Colombia | 30 | 0 | 15 | 11 |

The UPRA statement has consecutive current and prior year columns. Two rows put a detached minus before both balances. Three other negatives include one current year deficit and a repeated contra account. The sign gaps span 13.42 to 18.49 points between the minus box and first digit. All seven negatives come from this page. The sample does not measure longer gaps.

The TC 2000 table lists suppliers across two years. Dashed placeholders sit across a blank spacer from positive neighboring amounts. Ten values contain grouping periods and decimal commas. The labels cover the first thirteen supplier rows in both years. An adjacent clipped supplier name crossed the first loose rectangle for one amount. The final rectangles exclude that extra letter. All labels passed a source text check before locking.

The source URLs, full-report SHA-256 hashes, one-based original page numbers and visual labels are in truth.json. Rectangles use top-left PDF points in left, top, right and bottom order. Ignore whitespace, map the Unicode minus to ASCII hyphen and preserve every other printed character. Score standalone dashes separately.

## Reproduction

Use Python 3.12 with PyMuPDF 1.26.6, Pillow, curl and Poppler pdftoppm 26.05.0. Run in this directory.

```sh
python prepare.py /tmp/interval-pairs
cmp proof.json /tmp/interval-pairs/proof.json
```

The recipe verifies the truth and full-report hashes. For offline use, place each original report in the destination under cache/i410.pdf and cache/i501.pdf. The punctuation fault matches the preceding panel. A minus maps to V, a decimal point to an at sign, a comma to a caret and parentheses to L and M. The recipe modifies ToUnicode destinations and adds a damaged WinAnsi mapping for simple TrueType fonts missing an explicit map. It verifies all 62 changed strings and the untouched PDF objects and streams.

During single-page isolation the recipe skips form widgets. The source UPRA report contains one signature widget outside the table. With annotations disabled in MuPDF at 144 dpi the isolated page matches UPRA exactly and shows a maximum channel difference of 3/255 on TC 2000. All decoded page content streams match their source byte for byte. The isolated original and altered pages render identically in both MuPDF color modes and in Poppler. Poppler reports three Flate stream warnings on the UPRA source and its isolated copies. An independent 144 dpi full-report page render under Poppler reproduces the same pixel hashes as both isolated copies for each publisher. Rendering digests can depend on tool versions.
