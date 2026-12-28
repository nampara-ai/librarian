"""Vouch for complete physical cells in either engine's output."""

from bisect import bisect_left, bisect_right
from copy import deepcopy
from statistics import median

from evidence import boxes, bridge, p


def frame(rails, y, xs, em):
    return bridge.rulings.cells(
        bridge.rulings.cuts([x for x, a, b in rails if a < y < b], 0.1 * em), xs
    )


def active(r, lookup):
    return [
        lookup[i]
        for value, ii in zip(r["values"], r["word_ids"], strict=True)
        if value is not None
        for i in ii
        if any(c.isdecimal() for c in lookup[i].t)
    ]


def body(table, lookup, which):
    rows = []
    for row in table["rows"]:
        digits = active(row, lookup)
        if not digits:
            continue
        rows.append(
            (
                median(w.y for w in digits),
                median(w.em for w in digits),
                min(which[w.i] for w in digits),
                row,
            )
        )
    return rows


def headings(table, rows, ls, lookup, page, xs, which):
    # A common header frame may differ from the body dividers.
    # Use actual ink bounds to force an independent rule intersection.
    proxy = [
        (i, [], [], dict(cells=[dict(col=j, bbox=dict(w=0)) for j in range(len(xs))]))
        for _, _, i, _ in rows
    ]
    paths = boxes(page, ls, rows[0][2], proxy, list(range(len(xs))), xs)
    if not paths:
        return False
    # Resolve a singleton in a row of merged groups. Require two
    # independent siblings on the same two text baselines.
    peers = [
        path
        for path in paths
        if len(path) == 2
        and len({which[w.i] for w in path[0]}) == len({which[w.i] for w in path[1]}) == 1
    ]
    if len({tuple(p.ids(path[0])) for path in peers}) >= 2:
        levels = {(which[a[0].i], which[b[0].i]) for a, b in peers}
        if len(levels) == 1:
            parent, child = levels.pop()
            for i, path in enumerate(paths):
                if (
                    len(path) == 1
                    and parent < child
                    and {which[w.i] for w in path[0]} == {parent, child}
                ):
                    paths[i] = [[w for w in path[0] if which[w.i] == n] for n in (parent, child)]
    keys = [[p.ids(words) for words in path] for path in paths]
    labels = [[p.text(words) for words in path] for path in paths]
    if labels == table["columns"] or len(set(map(tuple, labels))) != len(xs):
        return False

    def words(groups):
        return {i for path in groups for level in path for i in level}

    if words(keys) != words(table["header_word_ids"]):
        return False
    # A child must keep its exact leaf. Parents must form one laminar tree.
    if any(
        a[-1] != b[-1] and [i for g in a for i in g] != [i for g in b for i in g]
        for a, b in zip(keys, table["header_word_ids"], strict=True)
        if b
    ):
        return False
    table["previous_header_word_ids"] = table["header_word_ids"]
    table.update(header_word_ids=keys, columns=labels)
    table["review"].append("physical_span")
    return True


def inspect(table, page, ls, which, lookup, rails, marks, ys, reserved, stats):
    xs = table["positions"]
    if not 2 <= len(xs) <= p.MAX_COLS or len(xs) != len(table["columns"]):
        return False
    rows = body(table, lookup, which)
    if not 3 <= len(rows) <= p.MAX_ROWS or len(rows) * (len(rails) + len(marks)) > 2_000_000:
        return False
    changed = False
    if (
        table["page"] == table["header_page"]
        and "incomplete_heading" not in table["review"]
        and rails
    ):
        if headings(table, rows, ls, lookup, page, xs, which):
            stats["span_reassigned"] += 1
            changed = True
    if not marks:
        return changed
    for k, (y, em, _, r) in enumerate(rows):
        # Require the marker to have a unique nearest baseline. Verify the
        # complete enclosure at the mark and the amount separately.
        nearby = marks[bisect_left(ys, y - 0.84 * em) : bisect_right(ys, y + 0.84 * em)]
        nearby = [w for w in nearby if w.i not in reserved]
        if not nearby:
            continue
        edges = frame(rails, y, xs, em)
        if not edges:
            # A small raised mark lost by row fitting remains a hazard
            # even when the table has no enclosing rules. Without a
            # physical boundary never decide which neighbor owns it.
            digits = active(r, lookup)
            if not digits:
                continue
            for w in nearby:
                if which[w.i] in {which[d.i] for d in digits}:
                    continue
                if w.x <= max((lookup[i].r for i in r["label_word_ids"]), default=0):
                    continue
                if w.x > max(d.r for d in digits) + 4 * em:
                    continue
                if any(z.i != w.i and any(c.isdecimal() for c in z.t) for z in ls[which[w.i]]):
                    continue
                for j, ids in enumerate(r["word_ids"]):
                    if r["values"][j] is None:
                        continue
                    if min(max(w.left - lookup[i].r, lookup[i].left - w.r) for i in ids) > 5 * em:
                        continue
                    table["held_word_ids"].append([*ids, w.i])
                    r["values"][j] = r["formats"][j] = None
                    r["word_ids"][j] = []
                    stats["unbounded_sign_held"] += 1
                    table["review"] = list(
                        dict.fromkeys(table["review"] + ["unassigned_operand", "ambiguous_sign"])
                    )
                    changed = True
            continue
        for j, ids in enumerate(r["word_ids"]):
            if r["values"][j] is None:
                continue
            a, b = edges[j : j + 2]
            extra = [w for w in nearby if w.r >= a and w.left <= b]
            if not extra:
                continue
            tokens = [lookup[i] for i in ids]
            merged = sorted(tokens + extra, key=lambda w: w.left)
            grounded = all(
                w.left > a and w.r < b and frame(rails, w.y, xs, em) == edges for w in merged
            )
            isolated = all(
                abs(w.y - y) + 0.12 * em < abs(w.y - rows[n][0])
                for n in (k - 1, k + 1)
                if 0 <= n < len(rows)
                for w in extra
            )
            clear = all(v.r < z.left for v, z in zip(merged, merged[1:], strict=False))
            raw = "".join(w.t for w in merged)
            pair = p.parse(raw)
            if (
                pair
                and pair[0] is not None
                and grounded
                and isolated
                and clear
                and all(w.i not in reserved for w in extra)
                and abs_value(pair[0]) == abs_value(r["values"][j])
                and pair[1] == r["formats"][j]
                and all(w.t.translate(p.NEG) in ("-", "+", "(", ")") for w in extra)
            ):
                r.setdefault("before_sign_check", []).append(
                    dict(column=j, words=ids, value=r["values"][j])
                )
                r["word_ids"][j] = p.ids(merged)
                r["values"][j], r["formats"][j] = pair
                reserved.update(p.ids(extra))
                stats["cell_sign_bound"] += 1
                flag = "cell_sign_evidence"
            else:
                table["held_word_ids"].append(p.ids(merged))
                r["values"][j] = r["formats"][j] = None
                r["word_ids"][j] = []
                stats["cell_sign_held"] += 1
                table["review"].append("unassigned_operand")
                flag = "ambiguous_sign"
            table["review"] = list(dict.fromkeys(table["review"] + [flag]))
            changed = True
    return changed


def abs_value(s):
    return s.lstrip("-")


def audit(page, batch, stats):
    if not batch or len(page["words"]) > p.MAX_WORDS or len(page["rules"]) > p.MAX_WORDS:
        return batch, False
    rails = bridge.rulings.rail_index(page)
    if len(rails) > 2048:
        return batch, False
    ls, which = bridge.geometry.row_index(page)
    lookup = {w.i: w for row in ls for w in row}
    marks = sorted(
        [w for w in lookup.values() if w.t.translate(p.NEG) in ("-", "+", "(", ")")],
        key=lambda w: w.y,
    )
    ys = [w.y for w in marks]
    reserved = {i for t in batch for r in t["rows"] for ii in r["word_ids"] for i in ii}
    result = deepcopy(batch)
    changed = False
    for t in result:
        if inspect(t, page, ls, which, lookup, rails, marks, ys, reserved, stats):
            changed = True
    return (result, True) if changed else (batch, False)
