# Untouched financial report audit

The 12 unaltered PDFs yielded zero sign or separator findings. Every reported page and flag count reconciled with the source inventory. There were no flagged regions for visual adjudication. This result measures review workload. The correctness of unflagged amounts remains unknown.

The CLI reported 5,459 candidate runs on 232 pages. It classified 4,192 runs as readable, across 186 pages in 11 reports. That leaves 1,267 candidate runs without a reading. A run can include text outside an account balance. Counts of runs cannot serve as counts of verified financial values.

Of 277 pages, 91 had no readable run. These include 46 pages with candidates, 19 unskipped pages with no candidates and 26 rotation skips. PyMuPDF confirmed rotation on every skipped page, including all 20 pages in ac03. Two unskipped pages had no recorded glyphs.

To reproduce the coverage totals and enumerate every flag, set I to this script directory, M to the frozen source manifest, P to the original PDF folder and R to the CLI results folder. The script accepts one source ID per PDF and its matching JSON report. It reads the original PDFs offline to verify source hashes, page counts and rotation metadata.

```sh
python3 -B "$I/inspect_control.py" "$M" "$P" "$R" > measured.json
cmp measured.json "$I/coverage.json"
```
