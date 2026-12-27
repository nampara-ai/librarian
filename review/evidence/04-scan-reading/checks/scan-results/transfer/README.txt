Searchable raster ruling challenge

Frozen before running either binary. Thirty synthetic financial reports
carry one table each, six examples for each of five line treatments. They
vary family, weight, resolution, row count, column count, number format
and spacing. Eighteen control pages have equal-width horizontal lines
near prose, paired columns or fill-in lines and contain no tables.
Every source is rasterized and given an accurately placed hidden transcript.
This tests layout given known words. It does not assess recognition.

Score the multiset of nonempty structured cells by exact row, column,
rowspan, colspan and whitespace-normalized text over all tables on each
page. Report summed matches, predictions and references, micro F1,
pages with one fully correct table, and pages triggering any predicted
table on controls. Empty table output on a positive counts as a miss.
Keep all pages and only report aggregate scores. The design and code are
frozen before testing. No tuning on challenge results.

In an empty directory with generate.py, check.py and this README.txt,
use Python 3.12, PyMuPDF 1.26.6, ReportLab 4.4.10, set PDFIUM, run
    python generate.py
    python check.py /path/to/baseline /path/to/candidate
The tests used one logical CPU and the parse command with OCR off.
