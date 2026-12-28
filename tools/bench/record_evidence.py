"""Attach read-only measurements to a records report, keeping monetary figures intact.

Use an authentic local report from the frozen records reader. The input and
the output can contain sensitive personal information. Output is a research
envelope, with no authority to post or reconcile an added measurement.
"""

import argparse
import json
import sys
from decimal import Decimal
from pathlib import Path

from record_observations import export


def combine(report):
    """Prefer an existing figure at every contributing source coordinate."""
    measurements = export(report)
    rows = {}
    for table in report["tables"]:
        for row in table["records"]:
            key = (table["page"], table["element"], row["row"])
            if key in rows:
                raise ValueError("Repeated source row")
            occupied = {}
            for f in row["figures"]:
                if f["col"] not in f["parts"]:
                    raise ValueError("Numeric anchor absent from figure")
                for addr in f["parts"]:
                    if addr in occupied:
                        raise ValueError("Conflicting source figures")
                    occupied[addr] = f
            rows[key] = (row["label_col"], occupied)

    added, held = [], []
    seen = set()
    existing = 0
    for obs in measurements["observations"]:
        key = (obs["page"], obs["element"], obs["row"])
        col = obs["col"]
        if (key, col) in seen:
            raise ValueError("Repeated measurement address")
        seen.add((key, col))
        label, claimed = rows[key]
        prior = claimed.get(col)
        if label is not None and label != obs["label_col"]:
            reason = "label_conflict"
        elif prior is None:
            added.append(obs)
            continue
        elif prior["col"] != col:
            reason = "part_of_other_figure"
        elif Decimal(prior["decimal"]) != Decimal(obs["decimal"]):
            reason = "value_conflict"
        else:
            existing += 1
            continue
        held.append({"reason": reason, "observation": obs})

    return {
        "schema": "librarian-evidence-experiment-v1",
        "report": report,
        "additional_observations": added,
        "agreements": existing,
        "held": held,
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("report", type=Path)
    args = parser.parse_args()
    result = combine(json.loads(args.report.read_bytes()))
    json.dump(result, sys.stdout, ensure_ascii=False, sort_keys=True)
    print()


if __name__ == "__main__":
    main()
