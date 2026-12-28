# Latin American accounting transfer panel

Five first-party public reports from four countries provide 333 visually verified positions. The 282 numeric fields include 68 detached negatives, nine parenthesized negatives and 205 unsigned numbers. The other 51 fields are standalone dashes.

| ID | Issuer | Country | PDF page | Wide | Parenthesized | Unsigned | Dashes | Wide sign gaps in points |
| --- | --- | --- | ---: | ---: | ---: | ---: | ---: | --- |
| u002 | ESE Hospital de La Vega | Colombia | 1 | 27 | 0 | 79 | 5 | 8.12 to 42.79 |
| u205 | Club Esmeralda | Peru | 24 | 0 | 9 | 38 | 9 | |
| u228 | Instituto de Auditores Internos de la República Dominicana | Dominican Republic | 14 | 0 | 0 | 32 | 9 | |
| u405 | Associação dos Amigos do Museu Judaico no Estado de São Paulo | Brazil | 21 | 36 | 0 | 31 | 28 | 6.33 to 33.86 |
| u411 | Associação de Combate ao Câncer em Goiás | Brazil | 34 | 5 | 0 | 25 | 0 | 15.77 to 29.78 |

## Reading the results

* The u002 relative-change column occupies zero-based target indices 83 through 110. It has 26 numeric rates, including nine detached negatives, and two dashes. That leaves 256 monetary values, including 59 detached negatives and nine parenthesized negatives.
* u002 places several minuses on the same row. u405 combines adjacent negatives with standalone dashes in asset and depreciation schedules. u411 shows period balances and a single-column movement schedule with decimal commas. u205 uses parentheses on disposal amounts. u228 tests empty cells next to positive expenses.
* Score the amount strings as printed. Strip whitespace, fold a Unicode minus to the ASCII hyphen and preserve separators, decimal places and parentheses. Treat dashes separately. The rectangles use left, top, right and bottom in PDF points from the top left. Gap measurements run from the source minus box to the first digit box.
* The fields include repeated amounts and totals. Two publishers contribute 63 of 68 detached negatives. Report the results by issuer and treat original and altered pages as pairs.

## Independence and checks

Fresh Spanish and Portuguese public searches supplied candidate URLs. Selection favored adjacent sign and number columns, decimal punctuation and empty controls. A prior and concurrent metadata screen covered 1,715 workspace files plus the folios, intact and reserve control manifests or source lists. No selected host name or source SHA-256 overlapped. This check is bounded by the available metadata. The collector knew previous panel results and had no reader predictions on the new documents.

Labels were transcribed from enlarged source images. A source text check revealed a transposed group on u002. A 12x crop confirmed 3,559,383,751 before lock. Every frozen field matches the raw embedded text and the visible text trace. There are 263 unique printed strings.

## Reproduction

Use Python 3.12, PyMuPDF 1.26.6, Pillow, curl and Poppler pdftoppm 26.05.0. Run in the directory containing the pinned truth and proof.

```sh
python prepare.py /tmp/reserve-replay
cmp proof.json /tmp/reserve-replay/proof.json
```

For offline replay place each full report under cache/ID.pdf at the destination, replacing ID with its identifier. The recipe checks full-report hashes and one-based page numbers listed in truth.json. Tool versions can affect reproduction of render hashes.

The fault maps a period to an at sign, comma to a caret, hyphen and minus to V, and parentheses to L and M. The recipe edits ToUnicode destinations or adds a WinAnsi-based map to simple fonts lacking a map, including the implicitly encoded simple TrueType fonts on u002. It preserves multi-character ligature destinations. A full-page text comparison enforces the same exact substitution for every character. Three numeric controls on u228 have no punctuation. All 330 other printed strings change.

The source content streams are preserved. At 144 dpi with color management disabled, isolated pages equal the full-source render, apart from a maximum channel difference of 2/255 on u228. Every isolated original and damaged pair renders pixel-identically under MuPDF with color management on and off and independently under Poppler.
