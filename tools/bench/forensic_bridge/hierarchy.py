"""Recover heading spans by interval geometry, with no text vocabulary."""

from itertools import pairwise
from statistics import median

import physical as p


def partition(groups, stations):
    """Fit ordered, indivisible captions to consecutive children.

    Enumerate possible end points of each contiguous group. Require a
    unique geometric explanation per step. The child stations are
    independent of the headings being assigned.
    """
    if not 1 < len(groups) < len(stations) <= p.MAX_COLS:
        return None
    pitch = median(b - a for a, b in pairwise(stations))
    out = []
    start = 0
    for i, words in enumerate(groups):
        center = (words[0].left + words[-1].r) / 2
        fits = [
            end
            for end in range(start, len(stations) - len(groups) + i + 1)
            if abs((stations[start] + stations[end]) / 2 - center) < pitch * 0.22
        ]
        if len(fits) != 1:
            return None
        out.append((start, fits[0] + 1))
        start = fits[0] + 1
    return out if start == len(stations) else None


def levels(lines, xs, bar, em):
    """Split spanning labels above a divider from stacked labels below it."""
    first = next((k for k, x in enumerate(xs) if x > bar["x"]), None)
    if first is None:
        return None
    left = xs[0] - (xs[1] - xs[0]) / 2
    leaf = [[] for _ in xs]
    upper = []
    for line in lines:
        title = []
        for w in line:
            if w.x < left:
                continue
            if w.y < bar["y"] and w.x > bar["x"]:
                title.append(w)
                continue
            k = min(range(len(xs)), key=lambda j: abs(w.x - xs[j]))
            if abs(w.x - xs[k]) > 0.5 * min(b - a for a, b in pairwise(xs)):
                return None
            leaf[k].append(w)
        if title:
            upper.append(p.fragments(title, em))
    if not all(leaf) or not upper:
        return None
    groups = sorted([g for row in upper for g in row], key=lambda g: g[0].left)
    # A wrapped second line of a caption sits within its parent's
    # horizontal extent. Reconnect it without assuming equal group sizes.
    merged = []
    for group in groups:
        if merged and group[0].left < max(w.r for w in merged[-1]):
            merged[-1] += group
        else:
            merged.append(group[:])
    order = {w.i: i for i, w in enumerate(w for row in lines for w in row)}
    # The complete envelope drives the geometric test. Restore line order
    # afterwards for verbatim text and evidence.
    shells = [[min(g, key=lambda w: w.left), max(g, key=lambda w: w.r)] for g in merged]
    intervals = partition(shells, xs[first:])
    if not intervals:
        return None
    paths = [[g] for g in leaf]
    for g, (a, b) in zip(merged, intervals, strict=True):
        for j in range(first + a, first + b):
            paths[j].insert(0, sorted(g, key=lambda w: order[w.i]))
    return paths


def numeric_tail(line):
    i = len(line)
    while i:
        pair = p.parse(line[i - 1].t)
        if not pair or pair[0] is None:
            break
        i -= 1
    if not i or not any(c.isalpha() for w in line[:i] for c in w.t):
        return [], []
    return line[:i], line[i:]


def recover(page, tables, ls, rails):
    """Rejoin horizontal fragments supported by independent native rows."""
    if len(tables) < 2:
        return
    links = {}
    for t in tables:
        for r in t["records"]:
            for c in r["cells"]:
                for i in c.get("words", []):
                    links[i] = (t["element"], r["row"])
    candidates = []
    for i, line in enumerate(ls):
        if not 4 <= len(line) <= 256:
            continue
        label, vals = numeric_tail(line)
        if not 3 <= len(vals) <= p.MAX_COLS:
            continue
        hits = {links[w.i] for w in vals if w.i in links}
        if len(hits) < 2 or len(hits) != len({tab for tab, _ in hits}):
            continue
        if sum(w.i in links for w in vals) < len(vals) * 0.6:
            continue
        candidates.append((i, label, vals, hits))
    if len(candidates) < 3:
        return
    # Separate schedules sharing the same page, not adjacent graphics.
    groups = {}
    for item in candidates:
        source = tuple(sorted(k for k, _ in item[-1]))
        groups.setdefault(source, []).append(item)
    for source, rows in groups.items():
        if len(rows) < 3:
            continue
        width = max(len(v) for _, _, v, _ in rows)
        dense = [v for _, _, v, _ in rows if len(v) == width]
        if len(dense) < 3 or 2 * len(dense) < len(rows):
            continue
        xs = [median(w.x for w in col) for col in zip(*dense, strict=True)]
        pitch = min(b - a for a, b in pairwise(xs))
        em = median(w.em for v in dense for w in v)
        if pitch < 2 * em:
            continue
        if any(abs(w.x - x) > 0.32 * pitch for v in dense for w, x in zip(v, xs, strict=True)):
            continue
        y = rows[0][2][0].y
        # An enclosing header block plus a partial internal divider
        # guards against fusing two independent side-by-side tables.
        rules = [
            r
            for r in page["rules"]
            if y - 20 * em < r["y"] < y and r["h"] < 0.35 * em and r["x"] + r["w"] >= xs[-1]
        ]
        frames = sorted({r["y"] for r in rules if r["x"] < rows[0][1][0].x and r["x"] < xs[0]})
        if len(frames) < 2 or y - frames[-1] > 4 * em:
            continue
        top, bottom = frames[-2:]
        bars = [
            r
            for r in rules
            if top + em < r["y"] < bottom - em and r["x"] > xs[0] - pitch * 0.5 and r["x"] < xs[-2]
        ]
        if len(bars) != 1:
            continue
        lines = [row for row in ls if top < row[0].y < bottom]
        if not lines or len(lines) > 30:
            continue
        paths = levels(lines, xs, bars[0], em)
        if not paths:
            continue
        columns = [[p.text(g) for g in path] for path in paths]
        if len(set(map(tuple, columns))) != len(columns):
            continue
        body = []
        held = []
        cut = xs[0] - pitch * 0.5
        for n, label, vals, hits in rows:
            # Never strip a potentially detached prefix or lose an
            # internal digit group by treating it as part of the stub.
            if any(w.x >= cut and any(c.isdecimal() for c in w.t) for w in label) or label[
                -1
            ].t.translate(p.NEG) in ("-", "+", "(", ")"):
                held.append(p.ids(label + vals))
                continue
            slots = [None] * width
            for w in vals:
                j = min(range(width), key=lambda j: abs(w.x - xs[j]))
                if slots[j] or abs(w.x - xs[j]) > 0.32 * pitch:
                    break
                slots[j] = w
            else:
                before = ls[n - 1] if n else []
                extra = []
                if (
                    before
                    and before[-1].r < cut
                    and (
                        before[-1].r > cut - pitch
                        or (0.4 * em < label[0].left - before[0].left < 2 * em and len(before) >= 2)
                    )
                    and 0 < vals[0].y - before[0].y < 2 * em
                    and before[0].y > bottom
                    and not any(p.parse(w.t) for w in before)
                ):
                    extra = before
                stub = extra + label
                body.append(
                    dict(
                        label=p.text(stub),
                        label_word_ids=p.ids(stub),
                        ordinal_word_ids=[],
                        prefix="",
                        joined_stub=bool(extra),
                        native_rows=sorted(hits),
                        bounded=False,
                        values=[p.parse(w.t)[0] if w else None for w in slots],
                        formats=[p.parse(w.t)[1] if w else None for w in slots],
                        word_ids=[[w.i] if w else [] for w in slots],
                    )
                )
                continue
            held.append(p.ids(vals))
        if len(body) < 3:
            continue
        title, unit, context = p.context(ls, ls.index(lines[0]))
        yield dict(
            page=page["number"],
            header_page=page["number"],
            columns=columns,
            header_word_ids=[[p.ids(g) for g in path] for path in paths],
            positions=xs,
            rows=body,
            title=title,
            unit=unit,
            context_word_ids=context,
            held_word_ids=held,
            suffix_sign_ids=[],
            review=["experimental", "native_rows", "inferred_edges", "unassigned_operand"],
            reconstruction=dict(method="horizontal", elements=source),
        )


def centered(rows, ls, first, em):
    """Find grouped single-line tiers when column dividers are absent.

    Require a repeated leaf, a unique contiguous partition and a separate
    common baseline for each tier. This can distinguish a single-child
    category from a line-wrapped label using neighboring categories.
    """
    if first < 2:
        return None
    cut = max(s[-1].r for _, s, _ in rows.values())
    leaves = p.fragments([w for w in ls[first - 1] if w.left > cut], em)
    if not 3 <= len(leaves) <= p.MAX_COLS:
        return None
    captions = [p.text(g).casefold() for g in leaves]
    if len(captions) == len(set(captions)):
        return None
    centers = [(g[0].left + g[-1].r) / 2 for g in leaves]
    pitch = min(b - a for a, b in pairwise(centers))
    if pitch < 3 * em:
        return None
    for head in range(first - 2, max(-1, first - 5), -1):
        if leaves[0][0].y - ls[head][0].y > 4 * em:
            break
        labels = p.fragments([w for w in ls[head] if w.left > cut], em)
        if not labels:
            continue
        spans = partition(labels, centers)
        if not spans:
            return None
        paths = [[g] for g in leaves]
        for group, (a, b) in zip(labels, spans, strict=True):
            for j in range(a, b):
                paths[j].insert(0, group)
        edges = (
            [centers[0] - (centers[1] - centers[0]) / 2]
            + [(a + b) / 2 for a, b in pairwise(centers)]
            + [centers[-1] + (centers[-1] - centers[-2]) / 2]
        )
        if edges[0] <= cut:
            return None
        return paths, edges, head
    return None
