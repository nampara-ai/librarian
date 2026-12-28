# Second independent financial-cell transfer panel

Five new public financial reports contribute 77 labeled positions and 71 distinct strings. The 26 separated negatives come from two Colombian health reports. The sample also includes 17 compact signed amounts and 34 unsigned controls.

| ID | Publisher | One-based page | Wide | Compact | Plain |
| --- | --- | ---: | ---: | ---: | ---: |
| p012 | Comerciacoop | 4 | 0 | 5 | 11 |
| p054 | Ajuntament de Burjassot | 6 | 0 | 5 | 9 |
| p153 | Tú Coop | 33 | 0 | 4 | 8 |
| p162 | Hospital Regional de Duitama | 3 | 12 | 0 | 5 |
| p355 | Subred Integrada de Servicios de Salud Sur | 33 | 14 | 3 | 1 |

## Selection

The independent collector searched publisher PDF reports for comparative financial accounts, particularly Spanish-language statements of financial position, budget variances, and healthcare and cooperative accounts. The same source screen across all searches required existing ToUnicode mappings and reviewed native sign counts, same-line gaps and rendered pages. Hosts and source SHA-256 digests were screened against prior and concurrent metadata, including 1,143 files in the final overlap check. No detector output or production code informed selection.

The collector transcribed complete amounts and styles from 1.15x to 4x images, then cross-checked against original native text. One additional candidate in the first numeric column on p162 showed a visible minus over invisible characters from the preceding description. Its rectangle also extracted those hidden characters. It failed the clean-source integrity requirement before the lock and remains outside the 77 cells. All five selected reports stayed in the panel.

Each `wide` target has a visibly separated minus. A subsequent geometry check measured 10.04 to 38.00 PDF points between the sign and first digit character boxes. Compact targets include 13 adjacent minuses and four parenthesized cells. Repeated values retain their own coordinates. On p355, the sample covers entire three-column rows with adjacent detached negatives. On p153, several values repeat in the total column across a column containing placeholders. The sample concentrates on Spanish-language accounts and includes just two publishers with wide signs. Report results by publisher and style.

## Reproduction

Use Python 3.12, PyMuPDF 1.26.6, curl and Poppler pdftoppm 26.05.0 for the reference configuration. Run from the directory containing `prepare.py` and `truth.json`.

```sh
python prepare.py /tmp/other-pairs
cmp proof.json /tmp/other-pairs/proof.json
```

The script downloads missing sources over HTTPS and validates the full-report fingerprints. For offline use, preload `/tmp/other-pairs/cache/<id>.pdf`. Each isolated page lies under `original` or `altered`. The truth file identifies full-report page numbers and top-left PDF rectangles in x0, y0, x1, y1 order. Ignore whitespace and normalize U+2212 to ASCII hyphen when comparing. Preserve every other character. Different software or platforms can change generated hashes.

## Integrity

The injected ToUnicode mapping changes opening and closing parentheses to H and I, hyphen and minus to W, comma to plus and point to question mark. The recipe checks source and altered text for every target, verifies the changed streams and compares unrelated object dictionaries and raw streams. MuPDF compares each source page and both isolated versions with ICC handling disabled. MuPDF with ICC enabled and Poppler each independently compare the isolated pair. All pixel checks run at 144 dpi. The proof includes each raster digest and both isolated PDF digests. These controlled faults measure transfer on the labeled pages. They cannot estimate natural defect prevalence.
