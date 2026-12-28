"""Independent geometry constraints for native table proposals."""

import sys
from collections import defaultdict
from itertools import pairwise
from pathlib import Path
from statistics import median

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "forensic_bridge"))
import bridge  # noqa: E402

p = bridge.physical


def interval(words):
    return min(w.left for w in words), max(w.r for w in words)


def positions(rows, n):
    """Find occupied lanes and require recurring right edges or centers."""
    cols = list(zip(*(group for _, _, group, _ in rows), strict=True))
    if len(cols) != n:
        return None
    samples = [
        [entry.tokens[-1] for entry in col if entry and entry.amount is not None] for col in cols
    ]
    if min(map(len, samples)) < 3:
        return None
    right = [median(w.r for w in col) for col in samples]
    xs = [median(w.x for w in col) for col in samples]
    if not all(a < b for a, b in pairwise(xs)):
        return None
    for i, col in enumerate(samples):
        if any(min(abs(w.r - right[i]), abs(w.x - xs[i])) > 1.6 * w.em for w in col):
            return None
    # Each column must have a common gap separating its value words
    # from both neighbors across the entire grid, currencies included.
    extents = [interval([w for v in col if v for w in v.tokens]) for col in cols]
    if any(a[1] >= b[0] for a, b in pairwise(extents)):
        return None
    return xs, extents


def period_paths(t, cols, lookup, which, xs, first):
    """Check native annual column names against the actual printed year row."""
    cells = {(r["row"], c["col"]): c for r in t["records"] for c in r["cells"]}
    native = {c["col"]: c for c in t["columns"]}
    paths = []
    years = []
    for j in cols:
        col = native.get(j)
        if not col or col.get("inferred_cells") or not col["path"]:
            return None
        groups = [
            [lookup[i] for i in cells.get(tuple(ref), {}).get("words", []) if i in lookup]
            for ref in col["header_cells"]
        ]
        if len(groups) != len(col["path"]) or any(
            not g or bridge.reader.norm(p.text(g)) != bridge.reader.norm(s)
            for g, s in zip(groups, col["path"], strict=True)
        ):
            return None
        yy = [w for g in groups for w in g if p.YEAR.fullmatch(w.t)]
        if len(yy) != 1 or any(which[w.i] >= first for g in groups for w in g):
            return None
        years.append(yy[0])
        paths.append(groups)
    if len({which[w.i] for w in years}) != 1:
        return None
    seq = [int(w.t[:4]) for w in years]
    if not (all(x < y for x, y in pairwise(seq)) or all(x > y for x, y in pairwise(seq))):
        return None
    pitch = min(b.x - a.x for a, b in pairwise(years))
    if pitch <= 0 or any(abs(x - w.x) >= pitch / 2 for x, w in zip(xs, years, strict=True)):
        return None
    return paths


def boxes(page, ls, first, rows, cols, xs):
    """Read merged headings using the borders active at each word's height.

    Repeated native rectangles establish the outer edge when the printer
    omitted its vertical. Each interior cut requires an actual rule. The
    changed sets of visible columns distinguish independent wrapped labels.
    """
    bands = []
    for _, _, _, n in rows:
        cells = {c["col"]: c for c in n["cells"]}
        boxes = [cells[j]["bbox"] for j in cols]
        if any(b["w"] <= 0 for b in boxes):
            continue
        if any(abs(a["x"] + a["w"] - b["x"]) > 1 for a, b in pairwise(boxes)):
            continue
        bands.append([b["x"] for b in boxes] + [boxes[-1]["x"] + boxes[-1]["w"]])
    if len(bands) < 3:
        # Some native cells store the ink box. Independently intersect
        # the dividers of the first and last physical lines in that case.
        low = median(w.y for w in ls[first])
        high = median(w.y for w in ls[rows[-1][0]])
        tolerance = 0.15 * median(w.em for w in ls[first])
        full = bridge.rulings.cuts(
            [x for x, a, b in bridge.rulings.rail_index(page) if a < low and b > high], tolerance
        )
        edges = bridge.rulings.cells(full, xs)
        if not edges:
            return None
    else:
        edges = [median(values) for values in zip(*bands, strict=True)]
    if any(abs(x - y) > 1 for band in bands for x, y in zip(band, edges, strict=True)):
        return None
    if not all(a < x < b for x, (a, b) in zip(xs, pairwise(edges), strict=True)):
        return None
    em = median(w.em for w in ls[first])
    y = median(w.y for w in ls[first])
    tol = 0.18 * em
    lines = [
        r for r in page["rules"] if r["w"] > em and r["h"] < em / 2 and y - 15 * em < r["y"] < y
    ]
    # Require a common cap and the dividers reaching into its interior.
    cap = [r["y"] for r in lines if r["x"] <= edges[0] + tol and r["x"] + r["w"] >= edges[-1] - tol]
    if not cap:
        return None
    rails = bridge.rulings.rail_index(page)
    if len(rails) > 2048 or len(lines) > 512:
        return None
    divs = []
    for edge in edges[1:-1]:
        hits = [(a, b) for x, a, b in rails if abs(x - edge) < tol and a < y and b > min(cap)]
        if not hits:
            return None
        divs.append(hits)
    top = max((c for c in cap if c <= min(a for g in divs for a, b in g) + tol), default=min(cap))
    # A single shared caption can occupy the strip between the start
    # of the exterior border and the first interior divider.
    outside = [
        a for x, a, b in rails if abs(x - edges[0]) < tol and b >= top - tol and a < top - tol
    ]
    if outside:
        top = max((c for c in cap if c <= min(outside) + tol), default=top)
    layers = defaultdict(list)
    for row in ls[max(0, first - 20) : first]:
        for w in row:
            if not (top < w.y < y and edges[0] < w.x < edges[-1]):
                continue
            cuts = (
                [0]
                + [
                    k
                    for k, g in enumerate(divs, 1)
                    if any(a - tol / 3 < w.y < b + tol / 3 for a, b in g)
                ]
                + [len(xs)]
            )
            span = next(((i, j) for i, j in pairwise(cuts) if edges[i] <= w.x < edges[j]), None)
            if not span:
                return None
            i, j = span
            if w.left < edges[i] - tol or w.r > edges[j] + tol:
                return None
            layers[i, j].append(w)
    if not all((j, j + 1) in layers for j in range(len(xs))):
        return None
    paths = [[] for _ in xs]
    for (a, b), group in sorted(layers.items(), key=lambda x: x[0][0] - x[0][1]):
        # Nested or disjoint spans only. Crossing intervals are ambiguous.
        if any(a < i < b < j for i, j in layers):
            return None
        for j in range(a, b):
            paths[j].append(group)
    return paths
