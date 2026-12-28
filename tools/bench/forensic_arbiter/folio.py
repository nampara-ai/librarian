"""Recover missing heading trees on fully populated, doubly numbered schedules."""

from copy import deepcopy
from itertools import pairwise

import continuity
from evidence import boxes, bridge, p
from safety import check_rows


def recover(page, old, ls, which, lookup):
    if (
        old["header_page"] != old["page"]
        or not {"repeated_heading", "incomplete_heading"}.intersection(old["review"])
        or {"ambiguous_sign", "reread_values", "reread_support"}.intersection(old["review"])
    ):
        return None
    size = len(old["columns"]) - 1
    if not 2 <= size < p.MAX_COLS or not 4 <= len(old["rows"]) <= p.MAX_ROWS:
        return None
    # Start from a withheld body. Require all numeric cells and a
    # recurring number in an independently headed right margin.
    sample = old["rows"][0]
    if not sample["word_ids"][0]:
        return None
    first = which[sample["word_ids"][0][0]]
    before = [
        w
        for row in ls[max(0, first - 18) : first]
        for w in row
        if w.t.casefold() in ("line", "row", "no.", "number", "#")
    ]
    if len(before) != 2:
        return None
    a, b = sorted(before, key=lambda w: w.x)
    if a.t != b.t or abs(a.y - b.y) > a.em / 2:
        return None
    rails = bridge.rulings.rail_index(page)
    if len(rails) > 2048 or len(rails) * size * len(old["rows"]) > 2_000_000:
        return None
    # Intersect verticals immediately above the full-width header rule.
    stops = [
        r["y"]
        for r in page["rules"]
        if r["w"] > b.x - a.x
        and r["x"] <= a.x
        and r["x"] + r["w"] >= b.x
        and a.y < r["y"] < ls[first][0].y
    ]
    if len(stops) != 1:
        return None
    end = stops[0] - 0.15 * a.em
    edges = bridge.rulings.cuts(
        [x for x, y, z in rails if y < end < z and a.x < x < b.x], 0.1 * a.em
    )
    # One divider isolates the left index from its label.
    if len(edges) != size + 2:
        return None
    index_cut = edges.pop(0)
    xs = [(lower + r) / 2 for lower, r in pairwise(edges)]
    candidates = []
    rows = []
    last = -1
    prior = max(0, which[a.i])
    for r in old["rows"]:
        if (
            len(r["values"]) != size + 1
            or any(v is None for v in r["values"])
            or any(len(ii) != 1 for ii in r["word_ids"])
        ):
            return None
        words = [lookup[ii[0]] for ii in r["word_ids"]]
        right = words.pop()
        if (
            not right.t.isascii()
            or not right.t.isdigit()
            or len(right.t) > 8
            or int(right.t) <= last
        ):
            return None
        last = int(right.t)
        n = which[right.i]
        if n <= prior or any(which[w.i] != n for w in words) or right.left < edges[-1]:
            return None
        block = [w for row in ls[prior + 1 : n + 1] for w in row]
        left = [w for w in block if w.r < index_cut and w.t == right.t]
        if len(left) != 1:
            return None
        start = which[left[0].i]
        if n - start > 3:
            return None
        region = [w for row in ls[start : n + 1] for w in row]
        stub = [w for w in region if index_cut < w.x < edges[0]]
        if (
            not stub
            or not set(r["label_word_ids"]) <= set(p.ids(stub))
            or not any(c.isalpha() for c in p.text(stub))
        ):
            return None
        if set(p.ids(region)) != set(p.ids(left + stub + words + [right])):
            return None
        if any(w.t.translate(p.NEG) in ("-", "+", "(", ")") for w in stub):
            return None
        if any(
            w.x <= lower or w.x >= u for w, (lower, u) in zip(words, pairwise(edges), strict=True)
        ):
            return None
        if r["prefix"] and r["prefix"] != right.t:
            return None
        tokens = [
            p.Entry([w], v, f)
            for w, v, f in zip(words, r["values"][:-1], r["formats"][:-1], strict=True)
        ]
        cells = [
            dict(col=j, bbox=dict(x=lower, w=u - lower))
            for j, (lower, u) in enumerate(pairwise(edges))
        ]
        candidates.append((n, stub, tokens, dict(cells=cells)))
        row = dict(
            r,
            label=p.text(stub),
            label_word_ids=p.ids(stub),
            prefix=right.t,
            ordinal_word_ids=p.ids(left),
            mirror_word_ids=[right.i],
            joined_stub=n > start,
        )
        for field in ["values", "formats", "word_ids"]:
            row[field] = r[field][:-1]
        rows.append(row)
        prior = n
    extents = [
        (min(v.left for v in col), max(v.r for v in col))
        for col in zip(*(c[2] for c in candidates), strict=True)
    ]
    if any(lower[1] >= r[0] for lower, r in pairwise(extents)):
        return None
    if not check_rows(candidates, xs, extents, lookup, rails, set()):
        return None
    paths = boxes(page, ls, first, candidates, list(range(size)), xs)
    if not paths:
        return None
    columns = [[p.text(group) for group in path] for path in paths]
    if len(set(tuple(map(bridge.reader.norm, c)) for c in columns)) != size:
        return None
    table = deepcopy(old)
    table["previous_header_word_ids"] = table["header_word_ids"]
    table.update(
        columns=columns,
        rows=rows,
        positions=xs,
        header_word_ids=[[p.ids(g) for g in path] for path in paths],
        election=dict(route="margin_sequence", edges=edges, index_header_ids=[a.i, b.i]),
    )
    table["review"] = [
        x for x in old["review"] if x not in ("repeated_heading", "incomplete_heading")
    ] + ["recovered_heading", "arbitrated"]
    continuity.fill_centered(table, ls, which, lookup, edges, index_cut)
    return table
