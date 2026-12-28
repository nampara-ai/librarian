"""Verify the independent reference and its arithmetic across physical pages."""

import json
import sys
from collections import Counter
from copy import deepcopy
from decimal import Decimal
from pathlib import Path

from blake3 import blake3
from prepare import MANIFEST, fingerprint, require

# Reference only. Positions are zero-based row ordinals on the first and last
# statement pages. The financing subtotal is followed by FX, net change,
# opening cash and closing cash in these signed source schedules.
ROWS = {
    "d0": (26, 36, 4),
    "d1": (18, 25, 4),
    "d2": (20, 32, 14),
    "d3": (24, 32, 13),
}


def reconcile(truth, manifest):
    counts = Counter()
    for name, (operating, investing, financing) in ROWS.items():
        pages = [
            truth[f"{name}@{i + 1}"]["rows"]
            for i in range(len(manifest["sources"][name]["panels"]))
        ]
        first, last = pages[0], pages[-1]
        detail = first[investing + 1 :] + [r for p in pages[1:-1] for r in p] + last[:financing]
        for n in range(3):

            def val(row, index=n):
                return Decimal(row["values"][index])

            # No actual vacancies are allowed to contribute a zero.
            require(all(not row["blank"] for row in detail), "Vacancy in financing detail")
            components = sum(val(r) for r in detail if r["values"][n] is not None)
            net, fx, delta, start, end = map(val, last[financing : financing + 5])
            require(components == net, "Financing subtotal")
            require(
                val(first[operating]) + val(first[investing]) + net + fx == delta, "Net movement"
            )
            require(start + delta == end, "Closing balance")
            counts.update(financing=1, movement=1, closing=1)
            if n:
                require(end == val(last[financing + 3], n - 1), "Closing to opening")
                counts["prior_year"] += 1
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
    middle = mutant["d0@2"]["rows"][0]["values"]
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
