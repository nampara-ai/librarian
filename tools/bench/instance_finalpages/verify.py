"""Verify signed cash movement, financing and closing balances."""

import json
import sys
from collections import Counter
from copy import deepcopy
from decimal import Decimal
from pathlib import Path

from blake3 import blake3
from prepare import MANIFEST, fingerprint, require

# Independent reference positions, zero-based with both page sequences stacked.
# Operating, investing, financing, FX, delta, opening, closing and financing detail.
ROWS = {
    "u0": (14, 23, 37, 38, 39, 42, 45, range(24, 37)),
    "u1": (24, 34, 45, None, 46, 47, 48, range(35, 45)),
    "u2": (19, 27, 37, 38, 39, 40, 41, range(28, 37)),
    "u3": (14, 19, 29, 30, 31, 34, 35, range(20, 29)),
}


def reconcile(truth, manifest):
    counts = Counter()
    for name, (op, inv, fin, fx, delta, start, end, detail) in ROWS.items():
        rows = truth[name + "@1"]["rows"] + truth[name + "@2"]["rows"]
        for j in range(len(manifest["sources"][name]["years"])):

            def value(i, n=j, data=rows):
                return Decimal(data[i]["values"][n])

            require(all(not rows[i]["blank"] for i in detail), "Vacancy")
            total = sum(value(i) for i in detail if rows[i]["values"][j] is not None)
            require(total == value(fin), "Financing subtotal")
            effect = value(fx) if fx is not None else Decimal(0)
            require(value(op) + value(inv) + value(fin) + effect == value(delta), "Movement")
            if name == "u3":
                deducted = value(32) if rows[32]["values"][j] is not None else Decimal(0)
                require(value(delta) - deducted == value(33), "Discontinued activities")
                counts["discontinued"] += 1
            change = value(33) if name == "u3" else value(delta)
            require(value(start) + change == value(end), "Closing balance")
            counts.update(financing=1, movement=1, closing=1)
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
    middle = mutant["u1@2"]["rows"][0]["values"]
    middle[0], middle[1] = middle[1], middle[0]
    try:
        reconcile(mutant, manifest)
    except ValueError as exc:
        if str(exc) != "Financing subtotal":
            raise
    else:
        raise ValueError("Displaced year survived")
    return dict(counts=totals, equations=checks, period_swap_rejected=True)


if __name__ == "__main__":
    print(json.dumps(main(Path(sys.argv[1])), sort_keys=True, indent=2))
