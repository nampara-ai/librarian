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

# Reference-only offsets across both pages in physical order.
# Operating, investing, financing, net change, opening and closing.
ROWS = {
    "r0": (21, 34, 44, 45, 46, 47),
    "r1": (15, 26, 52, 53, 56, 57),
    "r2": (15, 26, 52, 53, 56, 57),
    "r3": (18, 24, 40, 41, 42, 43),
    "r4": (23, 41, 52, 53, 54, 55),
    "r5": (20, 26, 43, 44, 45, 46),
    "r6": (21, 40, 53, 56, 57, 58),
    "r7": (19, 41, 66, 67, 68, 69),
}


def reconcile(name, truth):
    op, inv, fin, net, opening, closing = ROWS[name]
    first = truth[name + "@1"]["rows"]
    second = truth[name + "@2"]["rows"]
    rows = first + second
    checks = Counter()

    def get(i, j):
        v = rows[i]["values"][j]
        return Decimal(v) if v is not None else None

    def add(ids, j):
        return sum(v for i in ids if (v := get(i, j)) is not None)

    for j in range(3):
        if name in ("r1", "r2"):
            require(add(range(1, op - 1), j) == get(op - 1, j), "Adjustments")
            require(add([0, op - 1], j) == get(op, j), "Operating subtotal")
            checks.update(adjustments=1)
        else:
            require(add(range(op), j) == get(op, j), "Operating subtotal")
        require(add(range(op + 1, inv), j) == get(inv, j), "Investing subtotal")
        require(add(range(inv + 1, fin), j) == get(fin, j), "Financing subtotal")
        delta = add([op, inv, fin, *range(fin + 1, net)], j)
        require(delta == get(net, j), "Net movement")
        if name in ("r1", "r2"):
            require(add([net, net + 1], j) == get(net + 2, j), "Continuing operations")
            delta = get(net + 2, j)
            checks.update(continuing=1)
        require(delta + get(opening, j) == get(closing, j), "Cash rollforward")
        checks.update(operating=1, investing=1, financing=1, movement=1, closing=1)
        if j < 2:
            require(get(opening, j) == get(closing, j + 1), "Prior period mismatch")
            checks.update(previous=1)
        if name == "r5":
            require(get(closing, j) + get(closing + 1, j) == get(closing + 2, j), "Restricted cash")
            checks.update(restricted=1)

    # Test every way to assign the second page's three physical columns to
    # the first page. A fully separate supplementary sheet has no such proof.
    def links(j, k):
        if name == "r0":
            return add([op, inv], j) + get(fin, k) == get(net, k)
        if name == "r3":
            return get(opening, j) + get(net, j) == get(closing, k)
        if name == "r4":
            return True
        if name == "r6":
            return add(range(op + 1, inv), j) == get(inv, k)
        require(inv + 1 < len(first) < fin, "Expected split financing")
        return add(range(inv + 1, len(first)), j) + add(range(len(first), fin), k) == get(fin, k)

    good = [perm for perm in permutations(range(3)) if all(links(j, k) for j, k in enumerate(perm))]
    if name == "r4":
        require(len(good) == 6 and len(first) == closing + 1, "Supplemental control")
        checks.update(unresolved_permutations=6)
    elif name == "r7":
        require(good == [(0, 1, 2), (0, 2, 1)], "Expected unresolved financing tie")
        checks.update(financing_permutations=2)
        joint = [
            perm
            for perm in good
            if all(add([op, inv], j) + get(fin, k) == get(net, k) for j, k in enumerate(perm))
        ]
        require(joint == [(0, 1, 2)], "Ambiguous net movement")
        checks.update(rejected_permutations=5, additional_constraint=1)
    else:
        require(good == [(0, 1, 2)], "Ambiguous cross-page periods")
        checks.update(rejected_permutations=5)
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
                cuts = manifest["sources"][stem]["panels"][1]["cuts"]
                tokens = {w[4] for w in doc[1].get_text("words") if (w[0] + w[2]) / 2 >= cuts[0]}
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
