"""Count numeric-looking source cells and their representation in records.

This is a diagnostic on predictions. A token can be a date, ID, percentage
or real amount. An emitted figure can be incorrect. No reference labels
enter the computation. Only aggregate counters leave this process.
"""

import argparse
import json
import re
from collections import Counter, defaultdict
from pathlib import Path

NUMBER = re.compile(r"[(]?[+$£¥€₹−-]*\s*(?:[0-9]{1,3}(?:,[0-9]{3})+|[0-9]+)(?:\.([0-9]+))?%?[)]?")


def inventory(report, out):
    if report["schema"] != "librarian-records-v1":
        raise ValueError("Expected a v1 records report")
    out["totals"]["documents"] += 1
    for table in report["tables"]:
        counts = out["totals"]
        counts["tables"] += 1
        cols = {col["col"]: col for col in table["columns"]}
        size = 0
        figures = 0
        for row in table["records"]:
            if row["role"] == "header":
                continue
            claims = Counter(f["col"] for f in row["figures"])
            if any(n != 1 for n in claims.values()):
                raise ValueError("Repeated figure coordinates")
            figures += len(claims)
            for c in row["cells"]:
                text = c["text"].strip()
                if len(text) > 40 or not (m := NUMBER.fullmatch(text)):
                    continue
                size += 1
                k = c["col"]
                precision = len(m.group(1) or "")
                family = ("integer", "tenths", "hundredths", "finer")[min(precision, 3)]
                if k in claims:
                    status = "represented"
                elif row["role"] not in ("data", "total"):
                    status = "other_row_role"
                elif row["label_col"] is None or row["label_col"] != row["cells"][0]["col"]:
                    status = "missing_leading_label"
                elif row["label_col"] == k:
                    status = "numeric_label"
                elif not cols[k]["header_cells"]:
                    status = "missing_header"
                elif precision > 2:
                    status = "finer_than_hundredths"
                elif precision == 1:
                    status = "unclaimed_tenths"
                else:
                    status = "other_unclaimed"
                out["status"][status] += 1
                out[family][status] += 1
        counts["numeric_cells"] += size
        counts["figures"] += figures
        if size and not figures:
            counts["tables_with_numbers_and_no_figures"] += 1


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("reports", nargs="+", type=Path)
    args = p.parse_args()
    out = defaultdict(Counter)
    for path in args.reports:
        inventory(json.loads(path.read_bytes()), out)
    if sum(out["status"].values()) != out["totals"]["numeric_cells"]:
        raise ValueError("Incomplete inventory")
    print(json.dumps(out, sort_keys=True, indent=2))


if __name__ == "__main__":
    main()
