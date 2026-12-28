"""Secondary checks for ruled_review.py. Use the same inputs as the main scorer."""

import argparse
import json
from collections import Counter
from itertools import combinations
from pathlib import Path

from ruled_review import aligned, center_in, compact, score


def paired_counts(key, cells):
    """Count pairs jointly placed in order within one detected panel."""
    total = Counter()
    marked = []
    for *box, target in key:
        if compact(target):
            hits = [c for c in cells if aligned(box, c["rect"])]
            marked.append((box, hits[0] if len(hits) == 1 else None))

    for (a, first), (b, second) in combinations(marked, 2):
        for axis, group, order in [(1, "row", "col"), (0, "col", "row")]:
            overlap = min(a[axis + 2], b[axis + 2]) - max(a[axis], b[axis])
            span = max(a[axis + 2] - a[axis], b[axis + 2] - b[axis])
            distance = a[1 - axis] - b[1 - axis]
            if 5 * overlap < 3 * span or not distance:
                continue
            total[group + "_pairs"] += 1
            if first and second:
                total[group + "_located"] += 1
                total[group + "_aligned"] += (
                    first["group"] == second["group"]
                    and first[group] == second[group]
                    and (first[order] - second[order]) * distance > 0
                )
            break
    return total


def diagnostics(key, layout, review):
    (page,) = layout["pages"]
    sx, sy = review["width"] / page["width"], review["height"] / page["height"]
    cells = review["cells"]
    counts = paired_counts(key, cells)

    def pixels(box):
        x, y = box["x"], box["y"]
        return sx * x, sy * y, sx * (x + box["w"]), sy * (y + box["h"])

    def original(cell):
        return compact("".join(page["words"][i]["text"] for i in cell["words"]))

    tables = [
        (pixels(c["bbox"]), compact(c["text"]))
        for t in layout["document"]["elements"]
        if t["role"] == "table"
        for c in t["cells"]
    ]
    first = [(c["rect"], original(c)) for c in cells]
    second = [(c["rect"], c["proposal"] or s) for c, (_, s) in zip(cells, first, strict=True)]

    for *box, target in key:
        ref = compact(target)
        # Identical center-only test for both table outputs and the review preview.
        if ref:
            counts["nonblank"] += 1
            for label, values in [("table", tables), ("pixels", first), ("preview", second)]:
                inside = [s for r, s in values if s and center_in(r, box)]
                counts[label + "_exact"] += inside == [ref]

        hits = [c for c in cells if aligned(box, c["rect"])]
        if len(hits) != 1 or not hits[0]["attempted"]:
            continue
        cell = hits[0]
        old = original(cell)
        a, b = [compact(r["text"]) for r in cell["readings"]]
        if not a or a != b or a == old:
            continue
        kind = "withheld" if cell["proposal"] is None else "proposed"
        counts[kind + ("_right" if a == ref else "_wrong")] += 1
        counts[kind + "_original_exact"] += old == ref
    return counts


def audit(keys, images, layouts, reviews):
    score(keys, images, layouts, reviews)  # Validate the source digests and ownership first.
    total = Counter()
    for item in keys:
        stem = Path(item["file"]).stem
        layout = json.loads((layouts / (stem + ".layout.json")).read_bytes())
        review = json.loads((reviews / (stem + ".json")).read_bytes())
        total.update(diagnostics(item["cells"], layout, review))
    return total


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("key", "images", "layouts", "reviews"):
        parser.add_argument(name, type=Path)
    args = parser.parse_args()
    report = audit(json.loads(args.key.read_bytes()), args.images, args.layouts, args.reviews)
    print(json.dumps(report, sort_keys=True))
