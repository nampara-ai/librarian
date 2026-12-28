# Independent review after the label lock

All six altered-page outputs from the slots and grids runs match byte for byte. This includes proposed and unchanged values, cell boundaries, sign indices and ownership. The review used all 267 emitted bounding-box centers per run and checked them against the frozen rectangles.

| Printed group | Positions | Exact | Wrong | Empty |
| --- | ---: | ---: | ---: | ---: |
| Detached minus | 39 | 15 | 2 | 22 |
| Adjacent minus | 1 | 1 | 0 | 0 |
| Unsigned | 177 | 151 | 0 | 26 |
| Numeric total | 217 | 167 | 2 | 48 |

All 26 standalone placeholders stayed empty. Neither run emitted standalone numeric zero. Every exact detached sign came from the two ruled tables on f105 and f315. All 14 wide negatives on f131 were withheld.

Both wrong emissions are on f024, PDF page 3. The receivables and payables rows visibly print `-1,108,654,289` and `-16,621,326`. Both runs return the correct digits and commas without either minus. The description clip ends at x436.32 points. The minus starts at x438.72, outside the emitted cells whose left edges are x456.38 and x456.26. Both MuPDF and Poppler confirm the printed signs.

Of 98 outputs outside the labels, four carry signs. Page 14 of f105 confirms `-50.606`, `-18.846` and `-126.591` in its second variation table. The parenthesized 8 on f305 page 39 belongs to the telephone line in the footer. Both runs omit f105's labeled subtotal with an invisible minus and the second table's similar subtotal. These checks leave the frozen score unchanged.
