# shapes.bin

The network that `shape.rs` reads. It gives the likelihood of each of 452 characters for the drawing of a glyph, and of one more class for all other signs. It has three layers of 412 × 160, 160 × 160 and 160 × 453 weights, stored in 8 bits, and 171,042 bytes. It holds no outline and no drawing of a font.

## Source

The network was trained on font files from the packages of [Fontsource](https://fontsource.org) and on nothing else. `tools/glyph_shapes.txt` lists the 190 packages with version, licence, number of files and the digest of the package: 161 families of letters under OFL-1.1, two under Apache-2.0, one under UFL-1.0, and 26 families of other scripts and signs under OFL-1.1. The versions were looked up after the training. Every font file that was used is byte for byte the one in the listed package.

| | Families | Font files | Glyphs |
| --- | --- | --- | --- |
| Letters, trained | 148 | 1,236 | 170,160 |
| Letters, test only | 16 | 131 | 17,989 |
| Other signs, trained | 26 | 95 | 9,908 |
| Other signs, test only | | 19 | 2,003 |

The families for the test only are `abhaya-libre`, `catamaran`, `eb-garamond`, `gelasio`, `goudy-bookletter-1911`, `kalam`, `libertinus-serif`, `linden-hill`, `lora`, `mate`, `nunito-sans`, `public-sans`, `roboto-slab`, `stix-two-text`, `trirong` and `yanone-kaffeesatz`.

No font from a PDF file was used for the training. The network was trained once, for 12 rounds, a number that was fixed before. The network of the last round is the one in the file. No test chose the round, the size of the network or any other setting of the training.

## Commands

Python 3.12 with `numpy`, `fonttools` and `brotli`.

```
python tools/glyph_shapes.py fetch fonts
python tools/glyph_shapes.py draw fonts glyphs.npz
python tools/glyph_shapes.py train glyphs.npz net.npz
python tools/glyph_shapes.py write net.npz crates/librarian-native/src/parse/cipher/shapes.bin
```

The script was put together from the scripts of the training. From the listed packages it draws the same 188,149 letters and 11,911 other signs, value by value, that the network was trained and tested on. Its training gives the same weights as the script that was used, tried on invented glyphs. The last command makes `shapes.bin` again, byte for byte, from the network that was kept. The training was not repeated with this script. Its random numbers have fixed seeds, but the sums of the matrix library can differ from one computer to another in the last digit, so a new training need not give the same bytes.

## Test

After the last round the network names 96.5 % of the glyphs of the 16 families correctly and 68.0 % of the other signs as such. Of the glyphs of 40 font files of Linux, from the families Caladea, Carlito, DejaVu, FreeFont and Liberation, it names 93.8 %, and 98.0 % of the ASCII characters among them. These 40 files were used for this test only.

## Settings of the reader

The network is one of several witnesses. How the parser weighs them, and from which certainty on it prints a character, is set in `decode.rs` and `cipher.rs`. These settings are numbers in the program and no part of `shapes.bin`. They were chosen by measurement on fonts of PDF files:

- The weight of the letter pairs (`CONTEXT`) and the cost of a break in the order of the glyphs (`BREAK`) were chosen in 15 trials on 230 fonts with a sound character table, taken from 360 PDF files of the development half of ParseBench 2.
- The least certainty of a printed character (`SURE`, 0.9) and the test by the text recognizer were developed on 431 other fonts of the same files.
- The whole procedure was then tried once on 374 fonts of the same files that no choice had used. Of 1,472 digits 2 were printed wrong and 42 were left unread.

The other settings were set by hand and checked with PDF files.
