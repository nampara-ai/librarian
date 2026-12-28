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

# Reference-only offsets in reading order across the two physical pages.
# Operating, investing, financing, net change, opening, closing, FX.
ROWS = {
    "h0": (17, 29, 44, 45, 47, 48, 46),
    "h1": (16, 25, 44, 45, 46, 47, None),
    "h2": (16, 25, 42, 43, 44, 45, None),
    "h3": (19, 38, 61, 62, 63, 64, None),
    "h4": (19, 34, 41, 43, 44, 45, 42),
}


def reconcile(name, truth):
    op, inv, fin, net, opening, closing, fx = ROWS[name]
    first = truth[name + "@1"]["rows"]
    second = truth[name + "@2"]["rows"]
    rows = first + second
    require(inv + 1 < len(first) < fin, "Expected cross-page financing detail")
    checks = Counter()

    def get(i, j):
        v = rows[i]["values"][j]
        return Decimal(v) if v is not None else None

    def add(ids, j):
        return sum(v for i in ids if (v := get(i, j)) is not None)

    for j in range(3):
        require(add(range(0, op), j) == get(op, j), "Operating subtotal")
        require(add(range(op + 1, inv), j) == get(inv, j), "Investing subtotal")
        require(add(range(inv + 1, fin), j) == get(fin, j), "Financing subtotal")
        delta = add([op, inv, fin], j)
        if name == "h4":
            delta += get(fx, j)
        require(delta == get(net, j), "Net movement")
        total = delta + get(opening, j)
        if name == "h0":
            total += get(fx, j)
        require(total == get(closing, j), "Cash rollforward")
        checks.update(operating=1, investing=1, financing=1, movement=1, closing=1)
        if j < 2:
            require(get(opening, j) == get(closing, j + 1), "Prior period mismatch")
            checks.update(previous=1)
        if name in ("h1", "h2"):
            require(
                get(closing, j) + get(closing + 1, j) == get(closing + 2, j),
                "Restricted cash",
            )
            checks.update(restricted=1)
        if any(j in row["blank"] for row in rows[inv + 1 : fin]):
            checks.update(financing_with_blank=1)
    # Preserve the entire second page including its subtotal and ask whether
    # a different mapping to the first page would reconcile all three years.
    good = []
    for perm in permutations(range(3)):
        if all(
            add(range(inv + 1, len(first)), j) + add(range(len(first), fin), k) == get(fin, k)
            for j, k in enumerate(perm)
        ):
            good.append(perm)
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
