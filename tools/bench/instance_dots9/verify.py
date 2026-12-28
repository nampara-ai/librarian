"""Check annual identities, account swaps and the physical reference without predictions."""

import json
import re
import sys
from collections import Counter
from decimal import Decimal
from pathlib import Path

import pymupdf as pdf
from blake3 import blake3
from prepare import MANIFEST, amount, fingerprint, locate, norm, require

# Zero-based reference rows. A target is followed by the inclusive ranges
# of its printed components. Checks are independent of extraction results.
EQUATIONS = {
    "g000": {27: [(0, 26)], 36: [(28, 35)]},
    "g001": {20: [(0, 19)]},
    "g002": {12: [(0, 11)], 26: [(13, 25)], 32: [(27, 31)], 34: [(12, 12), (26, 26), (32, 33)]},
    "g003": {
        15: [(0, 14)],
        23: [(16, 22)],
        35: [(24, 34)],
        36: [(15, 15), (23, 23), (35, 35)],
        38: [(36, 37)],
        45: [(43, 44)],
    },
    "g004": {19: [(0, 18)], 27: [(20, 26)]},
}


def check(source, ref, boxes, equations):
    stats = Counter()
    require(blake3(source.read_bytes()).hexdigest() == ref["source_blake3"], "Wrong PDF")
    with pdf.open(source) as document:
        words = document[0].get_text("words")
    rows = ref["rows"]
    used = set()
    require(len(rows) == len(boxes), "Wrong anchor count")
    for i, (r, anchor) in enumerate(zip(rows, boxes, strict=True)):

        def selected(rect, words=words):
            a, b, c, d = rect
            return [
                (j, w[4])
                for j, w in enumerate(words)
                if a <= (w[0] + w[2]) / 2 <= c and b <= (w[1] + w[3]) / 2 <= d
            ]

        caption = selected(anchor)
        stats["separate_long_runs"] += sum(bool(re.fullmatch(r"[.]{6,}", v)) for j, v in caption)
        require(not r["blank"], "Unexpected blank")
        require(len(r["values"]) == len(ref["years"]), "Inconsistent width")
        for rect, v in zip(r["boxes"], r["values"], strict=True):
            evidence = selected(rect)
            require(evidence and amount("".join(t for j, t in evidence)) == v, "Wrong evidence")
            ids = {j for j, t in evidence}
            require(ids.isdisjoint(used), "Overlapping amounts")
            used.update(ids)
            y = (rect[1] + rect[3]) / 2
            require(anchor[1] - 1 <= y <= anchor[3] + 1, "Wrong row")
            stats["dash" if v is None else "signed"] += 1
            stats["negative"] += int(v is not None and v.startswith("-"))
            for j, other in enumerate(rows):
                if i == j:
                    continue
                equal = norm(r["label"]) == norm(other["label"])
                if abs(i - j) == 1 or equal:
                    top, bottom = boxes[j][1], boxes[j][3]
                    require(y < top - 1 or y > bottom + 1, "Ambiguous neighbor")
                    stats["same_label_swaps"] += int(equal)
                    stats["neighbor_swaps"] += int(abs(i - j) == 1)
    for target, intervals in equations.items():
        for j, total in enumerate(rows[target]["values"]):
            # Printed dashes contribute no arithmetic operand.
            terms = [
                rows[n]["values"][j] for start, stop in intervals for n in range(start, stop + 1)
            ]
            require(
                total is not None
                and sum(Decimal(v) for v in terms if v is not None) == Decimal(total),
                f"{source.name} subtotal row {target} period {j} failed",
            )
            stats["equations"] += 1
    return stats


def verify(root):
    spec = json.loads(MANIFEST.read_bytes())
    key = json.loads((root / "truth.json").read_bytes())
    boxes = json.loads((root / "label_boxes.json").read_bytes())
    require(
        spec["lock"] == fingerprint(key) and spec["label_lock"] == fingerprint(boxes),
        "Changed reference",
    )
    require(locate(root, spec["sources"], key) == boxes, "Physical anchors changed")
    pages = {k: check(root / "pdfs" / (k + ".pdf"), key[k], boxes[k], EQUATIONS[k]) for k in key}
    total = sum(pages.values(), Counter())
    require(
        total["signed"] == 482 and total["negative"] == 212 and total["dash"] == 61, "Inventory"
    )
    print(json.dumps(dict(pages=pages, total=total), indent=2, sort_keys=True))


if __name__ == "__main__":
    verify(Path(sys.argv[1]))
