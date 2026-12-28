"""Verify signed cash movement, financing and cross-year identities."""

import json
import sys
from collections import Counter
from copy import deepcopy
from decimal import Decimal
from pathlib import Path

from blake3 import blake3
from prepare import MANIFEST, fingerprint, require

# Printed identities for independent source verification only. Offsets are
# zero-based after stacking the two pages' keyed rows in physical order.
# Operating, investing, financing, FX, net change, opening, closing, financing detail.
ROWS = {
    "e0": (13, 25, 33, 34, 35, 36, 37, range(26, 33)),
    "e1": (17, 32, 39, 40, 41, 42, 43, range(33, 39)),
    "e2": (26, 39, 44, None, 46, 47, 48, range(40, 43)),
    "e3": (15, 23, 31, 32, 33, 34, 35, range(24, 31)),
}


def reconcile(truth, manifest):
    counts = Counter()
    for name, (op, inv, fin, fx, delta, start, end, detail) in ROWS.items():
        rows = truth[name + "@1"]["rows"] + truth[name + "@2"]["rows"]
        years = manifest["sources"][name]["years"]
        for n, year in enumerate(years):

            def val(i, j=n, rows=rows):
                return Decimal(rows[i]["values"][j])

            def subtotal(indices, j=n, rows=rows):
                values = []
                for i in indices:
                    row = rows[i]
                    require(j not in row["blank"], "Blank component")
                    if row["values"][j] is not None:
                        values.append(Decimal(row["values"][j]))
                return sum(values)

            require(subtotal(detail) == val(fin), "Financing subtotal")
            effect = val(fx) if fx is not None else Decimal(0)
            require(val(op) + val(inv) + val(fin) + effect == val(delta), "Net movement")
            require(val(start) + val(delta) == val(end), "Closing balance")
            counts.update(financing=1, movement=1, closing=1)
            previous = str(int(year) - 1)
            if previous in years:
                require(val(start) == val(end, years.index(previous)), "Prior closing")
                counts["prior_year"] += 1
            if name == "e1":
                require(subtotal(range(18, 32)) == val(inv), "Investment subtotal")
                counts["investment"] += 1
            if name == "e2":
                require(val(43) == val(fin) and val(45) == val(delta), "Alternate lines")
                require(subtotal((53, 54)) == val(55) == val(end), "Reconciliation")
                counts.update(repeated=2, cash_composition=1, cash_reconciled=1)
    return counts


def main(root):
    manifest = json.loads(MANIFEST.read_bytes())
    truth = json.loads((root / "truth.json").read_bytes())
    labels = json.loads((root / "label_boxes.json").read_bytes())
    require(fingerprint(truth) == manifest["truth"], "Wrong reference")
    require(fingerprint(labels) == manifest["label_boxes"], "Wrong label boxes")
    totals = {}
    for k, doc in truth.items():
        stem = k.split("@")[0]
        path = root / "pdfs" / (stem + ".pdf")
        require(doc["source_blake3"] == blake3(path.read_bytes()).hexdigest(), "Wrong source")
        counts = Counter()
        prev = -1
        for row, box in zip(doc["rows"], labels[k], strict=True):
            require(box[0] < box[2] and prev < box[1] < box[3], "Bad or overlapping label box")
            prev = box[3]
            counts["rows"] += 1
            for v in row["values"]:
                if v is None:
                    counts["absent"] += 1
                else:
                    counts["targets"] += 1
                    counts["negative"] += int(Decimal(v) < 0)
        counts["blank"] = sum(len(r["blank"]) for r in doc["rows"])
        totals[k] = counts
    checks = reconcile(truth, manifest)
    mutant = deepcopy(truth)
    middle = mutant["e1@2"]["rows"][0]["values"]
    middle[0], middle[1] = middle[1], middle[0]
    try:
        reconcile(mutant, manifest)
    except ValueError as exc:
        if str(exc) != "Investment subtotal":
            raise
    else:
        raise ValueError("Displaced year survived")
    return dict(counts=totals, equations=checks, period_swap_rejected=True)


if __name__ == "__main__":
    print(json.dumps(main(Path(sys.argv[1])), sort_keys=True, indent=2))
