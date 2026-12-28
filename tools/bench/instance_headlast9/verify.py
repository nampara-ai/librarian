"""Validate source, layout and cash-flow identities independently from extraction."""

import json
import sys
from collections import Counter
from decimal import Decimal
from itertools import permutations
from pathlib import Path

import pymupdf as pdf
from blake3 import blake3
from prepare import MANIFEST, fingerprint, require

# Full statement reference offsets by physical row in reading order.
# Operating, investing, financing, net change, opening and closing.
ROWS = {
    "v0": (20, 35, 43, 44, 45, 46),
    "v1": (15, 27, 34, 35, 36, 37),
}


def reconcile(name, truth):
    op, inv, fin, net, opening, closing = ROWS[name]
    cut = len(truth[name + "@1"]["rows"])
    rows = truth[name + "@1"]["rows"] + truth[name + "@2"]["rows"]
    require(cut == {"v0": 39, "v1": 35}[name], "Expected page break")
    checks = Counter()

    def amount(i, j):
        return Decimal(rows[i]["values"][j])

    def add(start, end, j):
        return sum(amount(i, j) for i in range(start, end) if rows[i]["values"][j] is not None)

    for j in range(3):
        require(add(0, op, j) == amount(op, j), "Operating subtotal")
        require(add(op + 1, inv, j) == amount(inv, j), "Investing subtotal")
        require(add(inv + 1, fin, j) == amount(fin, j), "Financing subtotal")
        require(
            amount(op, j) + amount(inv, j) + amount(fin, j) == amount(net, j),
            "Cash movement",
        )
        require(amount(net, j) + amount(opening, j) == amount(closing, j), "Closing balance")
        checks.update(operating=1, investing=1, financing=1, movement=1, closing=1)
        if j < 2:
            require(amount(closing, j + 1) == amount(opening, j), "Period carry")
            checks.update(carry=1)

    def agrees(j, k):
        if name == "v1":
            return (amount(op, j) + amount(inv, j) + amount(fin, j) == amount(net, k),)
        return (
            add(inv + 1, cut, j) + add(cut, fin, k) == amount(fin, k),
            amount(op, j) + amount(inv, j) + amount(fin, k) == amount(net, k),
        )

    for perm in permutations(range(3)):
        for decision in zip(*(agrees(j, k) for j, k in enumerate(perm)), strict=True):
            require(all(decision) == (perm == (0, 1, 2)), "Ambiguous or inconsistent periods")
        if perm != (0, 1, 2):
            checks.update(rejected_permutations=1)
    return checks


def main(root):
    manifest = json.loads(MANIFEST.read_bytes())
    truth = json.loads((root / "truth.json").read_bytes())
    labels = json.loads((root / "label_boxes.json").read_bytes())
    require(
        fingerprint(truth) == manifest["truth"] and fingerprint(labels) == manifest["label_boxes"],
        "Reference mismatch",
    )
    counts = {}
    for ref, part in truth.items():
        stem, pn = ref.split("@")
        path = root / "pdfs" / (stem + ".pdf")
        require(
            blake3(path.read_bytes()).hexdigest() == part["source_blake3"],
            "Wrong source",
        )
        with pdf.open(path) as doc:
            if pn == "2":
                tokens = {w[4] for w in doc[1].get_text("words")}
                require(
                    not tokens.issuperset(part["years"]),
                    "Periods printed on continuation",
                )
        c = Counter()
        bottom = -1
        for row, label in zip(part["rows"], labels[ref], strict=True):
            require(label[0] < label[2] and bottom - 0.1 < label[1] < label[3], "Label overlap")
            bottom = label[3]
            c.update(rows=1)
            for j, (v, box) in enumerate(zip(row["values"], row["boxes"], strict=True)):
                if j in row["blank"]:
                    require(
                        v is None and box == [0] * 4,
                        "Unexpected value in blank position",
                    )
                    c.update(blank=1)
                    continue
                require(box[0] < box[2] and box[1] < box[3], "Missing mark")
                cy = (box[1] + box[3]) / 2
                distances = [(max(0, cy - mark[3], mark[1] - cy), mark) for mark in labels[ref]]
                best, other = sorted(distances)[:2]
                require(
                    best[1] == label and best[0] < other[0] and best[0] < box[3] - box[1],
                    "Ambiguous label",
                )
                if v is None:
                    c.update(dash=1)
                else:
                    c.update(targets=1, negative=int(Decimal(v) < 0))
        counts[ref] = c
    return dict(counts=counts, checks={k: reconcile(k, truth) for k in ROWS})


if __name__ == "__main__":
    print(json.dumps(main(Path(sys.argv[1])), sort_keys=True, indent=2))
