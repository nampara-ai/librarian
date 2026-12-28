# Consecutive statements

This targeted development diagnostic uses the printed header pattern in af6d684.
The sixteen deterministic PDFs cover four layouts (three or four amount columns
under one parent, four or six under two parents) in Helvetica and Times.
Each layout has two matched pages. One page joins two six-row statements at
constant pitch with an underlined parent tier and complete second header.
The other keeps twelve rows in one statement and puts the same separators
around two amount rows. Both use horizontal rules alone.

Run with Python 3.12, ReportLab 4.4.10, PyMuPDF 1.26.6 and blake3 1.0.12.
Use fresh work paths outside the checkout. Omit both optional arguments to
verify source words, truth coordinates, the reference scorer and file hashes.

```sh
python tools/bench/record_consecutive/consecutive.py --work /absolute/new-directory \
  --pdfium /absolute/libpdfium.so --arms /absolute/base /absolute/candidate
```

The shared challenge runner checks fresh native parses, file identities and
zero duplicated or unassigned words. A failure aborts scoring. In report.json,
paired.correct_partition counts pages with a one-to-one table mapping by
source-word membership. single.split_tables counts false splits. Missing
tables and additional unmatched tables appear separately. Exact signed amounts
require the original row label and entire ordered header path. Membership
alone allows omitted cells. Interpret the two metrics together. These related
pages measure this layout pattern and carry no holdout weight.
