# Public financial pages and a separate natural date probe

The independent reviewer screened 67 public report URLs. PyMuPDF opened 49 reports with 48 distinct SHA-256 values. Five selected reports had no exact source hash, URL or publisher string matches in the checked prior Kepler metadata. The selection was purposive. Four reports offered varied embedded fonts, explicit digit maps and legible amount tables. A fifth had a natural private-use mapping. The reviewer worked without Librarian source code or predictions.

## Paired amount challenge

The reviewer read 24 printed amounts per page from raster images at 1.6 pixels per PDF point. The fixed windows and visual readings appear in `sources.json` with the publication URLs and SHA-256 values. They were recorded before validating those windows with PyMuPDF. The 96 windows contain 587 decimal digits and four parenthesized negatives. Each test PDF contains one page. Page references in this table use the publisher's original PDF sequence starting at 1.

| ID | Publisher | Page | Embedded fonts on page | Cells touched by partial swap |
| --- | --- | ---: | --- | ---: |
| r005 | Aqueduct Foundation | 8 | CIDFont+F1 and F2, Type0 | 17 |
| r010 | CARE Australia | 14 | Calibri, TrueType | 16 |
| r018 | Downing College, Cambridge | 43 | Optima, Type0 and TrueType | 20 |
| r027 | Bronx Council on the Arts | 7 | Arial, Type0 | 14 |

Each page has three variants. The original preserves the publisher's font programs and maps. The partial variant swaps the ToUnicode destinations for 3 and 8, changing 99 digits across 67 cells. Its other 29 cells measure collateral damage. The full variant replaces each decimal destination d with 9 − d, touching all 96 cells. The Arial range expansion preserves trailing punctuation. These are synthetic stresses with 96 shared targets. Score each group independently. The results do not estimate real-world defect frequencies.

Preparation compares embedded font and map digests before and after page isolation. It checks every nonedited PDF object and decoded stream against the isolated control, checks every expected mapped number with PyMuPDF, and verifies that each of the 12 outputs reproduces its original source page's 144 dpi RGB sample hash. See `proof.json` for hashes and change counts.

## Natural date probe

Meridian Energy's December 2011 half-year report contains the caption “Financial Year Ended 30 June” twice on PDF page 8 and once apiece on pages 9 and 14. All four printed days read 30. The National-BookItalic Type1 font at object 219 uses code 0x1F with glyph name `/three.LP` in encoding object 216. ToUnicode object 217 maps that code to U+E543. PyMuPDF reads the day as U+E543 followed by 0. `natural.py` keeps the entire publisher PDF byte-for-byte, checks the mapping and writes four 360 dpi context images to `captions/`. Count this as one repeated mapping defect, separate from the monetary tests.

## Reproduction

Use Python 3.12.16, PyMuPDF 1.26.6 and curl. Set E to the absolute path of this directory and start in an empty scratch directory. Optionally cache the five digest-pinned publisher PDFs as `inputs/ID.pdf`. Scripts fetch missing inputs over HTTPS. Use normal Python assertion settings.

```sh
python -B "$E/prepare.py"
python -B "$E/natural.py"
python -B "$E/test_preparation.py"
cmp "$E/proof.json" proof.json
```

The test converts PyMuPDF words to the scoring format and verifies the reference counts for each group. Expect 96 exact for original, 29 exact and 67 wrong numbers for partial, 96 wrong numbers for full, and four malformed dates for natural. Run the evaluated reader with word boxes enabled and a separate output directory per group. For each group, set GROUP to `original`, `partial`, `full` or `natural` and LAYOUTS to its output directory.

```sh
python -B "$E/score.py" --truth "$GROUP.json" --layouts "$LAYOUTS" --out "$GROUP-results.json"
```

The scorer sorts words by horizontal position within each window, using box centers in page points. It removes whitespace and an optional leading dollar sign, and normalizes two minus variants. It preserves commas, decimal punctuation and accounting signs. Missing output, malformed values, sign errors and plausible wrong numbers remain separate. This test measures recovery in known cells. It leaves table discovery, row assignment and reading order unmeasured.
