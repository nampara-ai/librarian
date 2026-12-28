# Trees that judge bold and italic type on scans

`strokes.bin` (bold) and `slants.bin` (italic) in `crates/librarian-core/src/layout/trees/` are fitted with these scripts, on made pages only. No PDF file of another person is used for the fit.

| Script | Does |
| --- | --- |
| `fonts.py` | Fetches 97 families of Fontsource in fixed versions, under OFL-1.1, Apache-2.0 or UFL-1.0 |
| `pages.py` | Writes pages with bold and italic words as HTML. The text is mixed from the documents of this repository; names, dates and amounts are made up |
| `print.mjs` | Prints them to images of 300 dots per inch and lists each word with its place and type |
| `wear.py` | Makes scans of them: turned, blurred, thinned, thickened, speckled |
| `examples/face_traits.rs` in `librarian-native` | Prints what the judge sees of each word on a page that was read |
| `fit.py` | Fits the trees, or measures them |
| `real.py` | Prints pages of real PDF files whose fonts are known. For the check only |

## The present trees

1. `fonts.py --out FONTS`
2. `pages.py FONTS docs/*.md --out s1/html --pages 400 --seed 1`, and the same with `--pages 1200 --seed 5`. 82 of the 97 families are used here. The other 15 are printed only with `--keep check`.
3. `print.mjs`, `wear.py`, then `librarian parse s1/worn -o s1/read --words` and `face_traits`.
4. `fit.py fit SEEN s1/worn s5/worn --out TREES --shares 0.161 0.042`

The fit used all 400 pages of seed 1 and these 199 pages of seed 5, the ones that had been read by then: 0-124 129 133 136-137 139 142 155-157 165 177 186 191 194-195 201 207 210 216 227 231-232 245 252 259 262 266 270 272-273 292 298 342 346-347 359 363 368 374 376-377 390 404 406 415 420-421 433 435 438 442 450 456 466 470 486 491-492 494-495 499 512 516 532-533 536 549 568-569 572-573 581 587 592. That makes 200,333 words. The two shares are the mean share of bold and of italic words in 362 PDF files of the open web that are not among the pages of `real.py`. They are two numbers; nothing else of these files enters the fit. LightGBM 4.6.0, 220 trees each.

## Measured

The judgment of the whole program, F1 of single words. The trees before these came from another session and the list of their training pages is not on file.

| Pages | Words | Bold, before | Bold, now | Italic, before | Italic, now |
| --- | --- | --- | --- | --- | --- |
| 100 made pages, 15 families that the fit never saw | 27,150 | 0.918 | 0.951 | 0.789 | 0.871 |
| 123 pages of real files, fonts known | 38,031 | 0.922 | 0.930 | 0.938 | 0.929 |

On the real pages 94 percent of the words reported as bold are bold and 92 percent of the bold words are found. For italic the figures are 95 and 91 percent.
