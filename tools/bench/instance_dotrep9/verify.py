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
    "g005": {
        19: [(0, 18)],
        28: [(20, 27)],
        37: [(29, 36)],
        38: [(19, 19), (28, 28), (37, 37)],
        40: [(38, 39)],
    },
    "g006": {
        14: [(0, 13)],
        19: [(15, 18)],
        26: [(20, 25)],
        28: [(14, 14), (19, 19), (26, 27)],
        30: [(28, 29)],
    },
    "g007": {
        13: [(0, 12)],
        20: [(14, 19)],
        29: [(21, 28)],
        30: [(13, 13), (20, 20), (29, 29)],
        32: [(30, 31)],
    },
    "g008": {10: [(0, 9)], 13: [(11, 12)]},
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
            require(total is not None, "No printed total")
            difference = sum(Decimal(v) for v in terms if v is not None) - Decimal(total)
            if difference:
                # The statement explicitly discloses rounding. Retain all four
                # residuals as failed exact identities in the audit.
                require(
                    source.stem == "g006"
                    and (target, j) in {(14, 2), (19, 0), (19, 1), (30, 2)}
                    and difference == Decimal("-0.1"),
                    f"{source.name} subtotal row {target} period {j} changed",
                )
                stats["printed_residuals"] += 1
            else:
                stats["exact_equations"] += 1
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
        total["signed"] == 359 and total["negative"] == 165 and total["dash"] == 23, "Inventory"
    )
    print(json.dumps(dict(pages=pages, total=total), indent=2, sort_keys=True))


if __name__ == "__main__":
    verify(Path(sys.argv[1]))
