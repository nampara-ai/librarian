"""Use surviving lines to locate the cells in a financial table header.

Printed verticals can continue through body rows. Follow them up from the
header separator and group the children at each change of vertical coverage.
Require a unique interval for every independently observed column position.
"""

from bisect import bisect_right
from collections import defaultdict
from itertools import pairwise
from statistics import median


def cuts(points, tolerance):
    groups = []
    for x in sorted(points):
        if not groups or x - groups[-1][0] > tolerance:
            groups.append([])
        groups[-1].append(x)
    return [median(g) for g in groups]


def rail_index(page):
    return [
        (r["x"], r["y"], r["y"] + r["h"]) for r in page["rules"] if r["h"] > r["w"] and r["h"] > 0
    ]


def cells(edges, xs):
    indices = [bisect_right(edges, x) for x in xs]
    if (
        not indices
        or indices[0] < 1
        or indices[-1] >= len(edges)
        or any(b - a != 1 for a, b in pairwise(indices))
    ):
        return []
    return edges[indices[0] - 1 : indices[-1] + 1]


def printed(page, ls, start, xs, em, y, lower):
    n = len(xs)
    lines = [
        (i, w)
        for i, line in enumerate(ls[max(0, start - 14) : start], max(0, start - 14))
        for w in line
        if max(lower, y - 12 * em) < w.y < y
        and w.x >= xs[0] - (xs[1] - xs[0])
        and w.x <= xs[-1] + xs[-1] - xs[-2]
    ]
    if not lines or len(lines) > 1024:
        return None
    rails = rail_index(page)
    horizontal = [
        (r["y"], r["x"], r["x"] + r["w"])
        for r in page["rules"]
        if r["w"] > em and r["h"] < em * 0.4 and max(lower, y - 12 * em) < r["y"] < y
    ]
    if len(horizontal) > 512 or len(rails) > 1024:
        return None
    tol = 0.15 * em
    # Joined segments can form a complete baseline even when the
    # publisher paints a separate border for each cell.
    for bottom in reversed(cuts([h for h, _, _ in horizontal], tol)[-6:]):
        if y - bottom > 6 * em:
            continue
        bar = [(left, right) for h, left, right in horizontal if abs(h - bottom) < tol]
        if any(not any(left < x < right for left, right in bar) for x in xs):
            continue
        vertical = [
            (x, top, end)
            for x, top, end in rails
            if top < bottom - em * 0.45 and end >= bottom - tol
        ]
        edges = cells(cuts([x for x, _, _ in vertical], tol), xs)
        if not edges:
            continue
        top = max(lower, min(h for x, h, _ in vertical if edges[0] - tol <= x <= edges[-1] + tol))
        if top >= bottom or top < y - 14 * em:
            continue
        active = [(x, h) for x, h, _ in vertical if edges[0] - tol <= x <= edges[-1] + tol]
        layers = defaultdict(list)
        good = True
        for i, w in lines:
            if not (top < w.y < bottom and edges[0] < w.x < edges[-1]):
                continue
            div = cuts([x for x, h in active if h < w.y], tol)
            k = bisect_right(div, w.x)
            if k == 0 or k >= len(div) or w.left < div[k - 1] - tol or w.r > div[k] + tol:
                good = False
                break
            js = tuple(j for j, x in enumerate(xs) if div[k - 1] < x < div[k])
            if not js:
                good = False
                break
            layers[js].append((i, w))
        if not good or any((j,) not in layers for j in range(n)):
            continue
        paths = [[] for _ in xs]
        ids = [[] for _ in xs]
        for js, pairs in sorted(layers.items(), key=lambda kv: -len(kv[0])):
            for j in js:
                paths[j].append(" ".join(w.t for _, w in pairs))
                ids[j].append([w.i for _, w in pairs])
        return paths, ids, min(i for pairs in layers.values() for i, _ in pairs)
    return None


def segmented_cut(page, xs, y, em):
    # A row of touching individual rules brackets cells of unequal widths.
    rows = defaultdict(list)
    for r in page["rules"]:
        if r["w"] > em and r["h"] < em * 0.4 and y - 4 * em < r["y"] < y:
            rows[round(r["y"] / em, 1)].append((r["x"], r["x"] + r["w"]))
    for _, segments in sorted(rows.items(), reverse=True):
        if len(segments) < len(xs):
            continue
        selected = []
        for x in xs:
            part = [s for s in segments if s[0] < x < s[1]]
            if len(part) != 1:
                break
            selected.append(part[0])
        else:
            if all(abs(a[1] - b[0]) < em * 0.15 for a, b in pairwise(selected)):
                return selected[0][0]
    return None
