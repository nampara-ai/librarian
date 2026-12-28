# Independent four-edge measurements

Three fresh publishers contribute 45 distinct amounts with four visible borders each. The sample contains 23 minus signs, five parenthesized negatives and 17 unsigned controls. All explicitly signed values have compact signs. The sample contains no detached negatives.

| ID | Source | Report page | Cells | Layout |
| --- | --- | ---: | ---: | --- |
| p008 | Contraloría Departamental de Arauca | 20 | 15 | Tall and short rows with bottom-aligned text, negatives in parentheses and a narrow percentage column |
| p053 | Stadt Rees | 14 | 16 | German results table with shaded and unshaded columns and several adjacent negatives |
| p154 | Subred Norte, Bogotá | 29 | 14 | Two financial tables with different column alignments on one page |

The collector screened hosts and full-report hashes against prior and concurrent metadata. Selection used visible four-sided grids and printed signs. Labels came from 3x and 3.5x renderings before any detector runs. No production detector output or implementation informed these measurements.

## Geometry

Both rectangles use PDF points from the top left, in left, top, right, bottom order. The `cell` field gives each printed border's centerline, read from the source's filled vector rectangles. The `rect` field is a separate crop around the amount. It uses original character boxes with 0.75 points of padding, limited to a quarter point inside the borders. The amount preserves printed grouping, decimal punctuation, minus signs and parentheses. Whitespace is ignored. Source pages are one-based. Isolated files use page one.

The preparation script verifies every labeled amount inside both rectangles and independently checks all four edges on the full-report source and isolated page. Each edge needs a dark filled rule centered within 0.012 points and spanning the cell side apart from at most 0.51 points at each corner. Shared borders count once for each cell they bound. Compare the detector's four returned edges against `cell`, including any missing outputs in the denominator.

## Reproduction

With Python 3.12, PyMuPDF 1.26.6, Pillow and curl, run from the directory containing the recipe and truth.

```sh
python prepare.py /tmp/third-real
cmp proof.json /tmp/third-real/proof.json
```

Missing sources download via HTTPS. For offline use preload `/tmp/third-real/cache/<id>.pdf`. The recipe verifies pinned SHA-256 digests, extracts the unmodified page into `original/` and checks byte equality of the decoded page content. No mapping faults are injected. MuPDF rendering at 144 dpi with ICC management disabled differs by at most four intensity levels per channel on p008 and p053 after isolation. The p154 render matches exactly. The proof records both raster fingerprints, the measured maximum difference and the shared content hash. Reproduction hashes can depend on library version and platform.
