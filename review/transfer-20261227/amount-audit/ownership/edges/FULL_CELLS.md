# Third public panel, intact-page audit

I reviewed the three rendered originals at 1.6x with selected 3x crops. Each of the 45 full ruled cells held one visible amount. Adjacent signs belonged to their own records. No wrapped sign or second amount entered a labeled cell.

Run `python full_cells.py "$TRUTH" "$ORIGINAL_PDFS" "$ORIGINAL_JSON"` with the third panel truth file, original single-page PDF directory and matching original CLI JSON directory. The audit used pypdfium2 5.13.0 and PDFium 153.0.7999.0. It includes every nonspace glyph with positive box overlap against the full cell. Each printed string, ordered member list and sign index list agrees with exactly one overlapping reading. Counts are 15 on p008, 16 on p053 and 14 on p154.

## Limits

* Outside the labels, p008 page 20 wraps `146,126,012,008` across two lines in the first visible row. The fifth unchanged reading returns its final `8` alone. The script replays that region separately. The CLI proposes no edit there.
* Outside the labels the CLI also returns number-like account codes, header years and page or date tokens. This inspection covered selected additional readings.
* On p154 the printed SIMON BOLIVAR variance is `-583.053.162`. Subtracting the two displayed amounts yields `-583.053.163`. The label preserves the printed figure.
