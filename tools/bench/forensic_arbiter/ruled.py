"""Resolve a self-contained ruled schedule with one printed ordinal column."""

import re
from bisect import bisect_right
from itertools import pairwise
from statistics import median

from evidence import boxes, bridge, p


def recover(page, old, ls, which, lookup):
    size = len(old["columns"])
    if not 2 <= size <= p.MAX_COLS or len(old["rows"]) < 4 or old["header_page"] != old["page"]:
        return None
    if set(old["review"]) & {"reread_values", "reread_support"}:
        return None
    marks = [
        w
        for row in ls
        for w in row
        if w.t.casefold() in ("line", "number", "no.", "#", "row") and w is row[0]
    ]
    if len(marks) != 1:
        return None
    anchor = marks[0]
    em = anchor.em
    rails = bridge.rulings.rail_index(page)
    if len(rails) > 2048 or len(rails) < size + 1:
        return None
    # The source prints the last column's outer edge as the common
    # endpoint of three horizontal rules. Duplicate strokes are frequent.
    bars = [
        (r["y"], r["x"] + r["w"])
        for r in page["rules"]
        if r["w"] > em
        and r["h"] < em / 2
        and r["x"] < anchor.x
        and r["x"] + r["w"] > max(old["positions"])
    ]
    stops = bridge.rulings.cuts([y for y, x in bars], 0.18 * em)
    bottom = [y for y in stops if y > anchor.y]
    if not any(y < anchor.y for y in stops) or len(bottom) != 2:
        return None
    start, end = bottom
    if end - start < 5 * em:
        return None
    rights = [x for y, x in bars if start - 0.25 * em <= y <= end + 0.25 * em]
    if not rights or max(rights) - min(rights) > 0.25 * em:
        return None
    right = median(rights)
    edges = bridge.rulings.cuts(
        [
            x
            for x, a, b in rails
            if anchor.x < x < right - 0.25 * em and a < start and b >= end - 0.25 * em
        ],
        0.16 * em,
    )
    if len(edges) != size + 1:
        return None
    cut = edges.pop(0)
    edges.append(right)
    if any(b - a < 1.5 * em for a, b in pairwise(edges)):
        return None
    xs = [(a + b) / 2 for a, b in pairwise(edges)]
    if not all(a < x < b for x, (a, b) in zip(old["positions"], pairwise(edges), strict=True)):
        return None
    # Printed note definitions and the references are separate evidence.
    # A possible parenthesized negative matching a note is held for review.
    notes = {
        row[0].t[:-1]: p.ids(row)
        for row in ls
        if row[0].y > end
        and re.fullmatch(r"[1-9]\d?\.", row[0].t)
        and any(c.isalpha() for c in p.text(row))
    }
    body = [(i, row) for i, row in enumerate(ls) if start < row[0].y < end]
    if not body or len(body) > p.MAX_ROWS:
        return None
    # A raised note numeral can appear as its own text line. Join it
    # only into an actual pair of parentheses in the same physical slot.
    clean = []
    attached = set()
    for n, row in body:
        if not all(w.t in notes and w.x > edges[0] for w in row):
            continue
        if n + 1 >= len(ls):
            continue
        following = ls[n + 1]
        if not all(
            any(
                a.t == "(" and b.t == ")" and a.x < w.x < b.x and 0 < a.y - w.y < em
                for a, b in pairwise(following)
            )
            for w in row
        ):
            continue
        attached.add(n)
    for n, row in body:
        if n in attached:
            continue
        if n - 1 in attached:
            row = sorted(row + ls[n - 1], key=lambda w: w.x)
        clean.append((n, row))
    schedules = []
    for n, row in clean:
        if row[0].x < cut:
            a = row[0]
            if not a.t.isascii() or not a.t.isdigit() or len(a.t) > 8 or a.r > cut:
                return None
            if schedules and int(a.t) != int(schedules[-1][1].t) + 1:
                return None
            schedules.append((n, a, []))
            row = row[1:]
        if not schedules:
            return None
        if row and row[-1].x < edges[0] and any(w.x >= edges[0] for w in schedules[-1][2]):
            # Preserve the section between completed lines as context.
            continue
        schedules[-1][2].extend(row)
    if len(schedules) < 4:
        return None
    samples = []
    rows = []
    held = []
    references = {}
    marked_notes = set()
    for n, a, words in schedules:
        stub = [w for w in words if w.x < edges[0]]
        if not stub or not any(c.isalpha() for c in p.text(stub)):
            return None
        if any(w.left < cut - 0.2 * em or w.r > edges[0] + 0.2 * em for w in stub):
            return None
        groups = [[] for _ in xs]
        for w in words:
            if w.x < edges[0]:
                continue
            j = bisect_right(edges, w.x) - 1
            if j >= size or w.left < edges[j] - 0.1 * em or w.r > edges[j + 1] + 0.1 * em:
                return None
            groups[j].append(w)
        values = []
        for group in groups:
            raw = "".join(w.t for w in group)
            if not raw:
                values.append(None)
                continue
            mark = re.fullmatch(r"\(([1-9]\d?)\)", raw)
            pair = p.parse(raw)
            if mark and mark[1] in notes:
                pair = None
                references[mark[1]] = notes[mark[1]]
                marked_notes.update(p.ids(group))
            if not pair or len(group) > 1:
                held.append(p.ids(group))
                values.append(None)
                continue
            values.append(p.Entry(group, *pair))
        cells = [dict(col=j, bbox=dict(x=u, w=v - u)) for j, (u, v) in enumerate(pairwise(edges))]
        samples.append((n, stub, values, dict(cells=cells)))
        rows.append(
            dict(
                label=p.text(stub),
                label_word_ids=p.ids(stub),
                physical_line=n,
                ordinal_word_ids=[a.i],
                prefix=a.t,
                joined_stub=any(which[w.i] != n for w in stub),
                bounded=True,
                values=[v.amount if v else None for v in values],
                formats=[v.style if v else None for v in values],
                word_ids=[p.ids(v.tokens) if v else [] for v in values],
            )
        )
    if any(sum(row["values"][j] is not None for row in rows) < 2 for j in range(size)):
        return None
    groups = boxes(page, ls, body[0][0], samples, list(range(size)), xs)
    if not groups:
        return None
    columns = [[p.text(g) for g in path] for path in groups]
    if len(set(tuple(map(bridge.reader.norm, path)) for path in columns)) != size:
        return None

    def signed(data):
        return {
            (tuple(ii), v, fmt, j)
            for r in data
            for j, (ii, v, fmt) in enumerate(
                zip(r["word_ids"], r["values"], r["formats"], strict=True)
            )
            if v is not None
        }

    missing = signed(old["rows"]) - signed(rows)
    for ids, _, _, _ in missing:
        if all(lookup[i].y > end or lookup[i].y < start for i in ids):
            held.append(list(ids))
            continue
        if not any(set(ids) <= set(g) for g in held):
            return None
    if "ambiguous_sign" in old["review"]:
        old_held = {i for g in old["held_word_ids"] for i in g}
        for row in rows:
            for j, ids in enumerate(row["word_ids"]):
                if row["values"][j] is not None and set(ids) & old_held:
                    # Release a complete signed token only if all other
                    # held words are independently cited notes separated
                    # by a continuous rule at both word heights.
                    marks = old_held - set(ids)
                    if len(ids) == 1 and marks and marks <= marked_notes:
                        word = lookup[ids[0]]
                        if word.t.translate(p.NEG).startswith(("-", "+")) and all(
                            any(
                                min(word.x, lookup[q].x) < x < max(word.x, lookup[q].x)
                                and u < min(word.y, lookup[q].y)
                                and v > max(word.y, lookup[q].y)
                                for x, u, v in rails
                            )
                            for q in marks
                        ):
                            continue
                    held.append(ids)
                    row["word_ids"][j] = []
                    row["values"][j] = row["formats"][j] = None
    from copy import deepcopy

    t = deepcopy(old)
    t["previous_header_word_ids"] = t["header_word_ids"]
    t["review"] = [
        v for v in t["review"] if v not in ("repeated_heading", "incomplete_heading")
    ] + ["arbitrated", "numbered_schedule"]
    if held:
        t["review"].append("unassigned_operand")
    if references:
        t["review"].append("possible_footnote")
    t["held_word_ids"].extend(held)
    t.update(
        rows=rows,
        columns=columns,
        positions=xs,
        header_word_ids=[[p.ids(g) for g in path] for path in groups],
        election=dict(
            route="numbered_schedule", index_heading=anchor.i, edges=edges, note_ids=references
        ),
    )
    return t
