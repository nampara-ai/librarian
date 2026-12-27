Second searchable raster ruling challenge

This new test was designed after the first challenge's baseline saturated.
Both parser variants were already frozen. No further tuning on these results.
Thirty generated PDFs contain a two-line heading in the first column,
multiword categories and a second printed line in every other row. The next
value in each such entry wraps within a single cell. Each header and row
should remain a single record. Other columns contain ordinary amounts and
percentages. Deterministic horizontal and vertical shifts vary the printed
alignment. Line treatments, resolutions and font families vary as in the
first challenge. Negative controls are confined to that first challenge.

The metric is exact cell content at the correct zero-based coordinate with
correct rowspan and colspan. Normalize whitespace only. Extra nonempty cells
penalize precision. Missing ones penalize recall. All pages are scored.

In an empty directory with this README.txt, generate.py and check.py,
use Python 3.12, PyMuPDF 1.26.6 and ReportLab 4.4.10. Set PDFIUM and run

    python generate.py
    python check.py /path/to/baseline /path/to/candidate

The tests use a single logical CPU. Every page contains an artificial text
layer placed under known geometry, which eliminates recognition ambiguity.
