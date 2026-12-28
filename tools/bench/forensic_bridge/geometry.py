"""Constrain an amount grid with native row witnesses and printed heading spans."""

from bisect import bisect_right
from dataclasses import dataclass
from itertools import pairwise
from statistics import median

import hierarchy
import physical as p
import rulings


@dataclass
class Model:
    paths: list
    edges: list
    head: int
    method: str
    bands: list

    @property
    def centers(self):
        return [(a + b) / 2 for a, b in pairwise(self.edges)]


def centers(groups):
    return [(g[0].left + g[-1].r) / 2 for g in groups]


def solve(left, right, mids):
    """Fit adjoining field edges by reflecting each known cell center.

    Each center c gives a linear constraint e_i + e_(i+1) = 2c.
    Fixed endpoints overdetermine it. Spread the closure residual with
    alternating sign to minimize the sum of squared center errors.
    """
    if not mids or right <= left:
        return None
    edges = [left]
    for mid in mids:
        edges.append(2 * mid - edges[-1])
    n = len(mids)
    error = right - edges[-1]
    fit = [x + (-1) ** (n - i) * i * error / n for i, x in enumerate(edges)]
    widths = [b - a for a, b in pairwise(fit)]
    if min(widths) <= 0 or abs(error) / (2 * n) > min(widths) * 0.09:
        return None
    if max(widths) > min(widths) * 3:
        return None
    return fit


def row_index(page):
    ls = p.lines(page)
    which = {w.i: n for n, row in enumerate(ls) for w in row}
    return ls, which


def witnesses(native, ls, which):
    """Accept row labels only when the physical line agrees on word membership."""
    out = {}
    for row in native["records"]:
        if row["label_col"] is None or row["role"] == "header":
            continue
        cells = row["cells"]
        stub = next((c.get("words", []) for c in cells if c["col"] == row["label_col"]), [])
        indices = {which.get(i) for i in stub}
        if len(indices) != 1 or None in indices:
            continue
        n = indices.pop()
        line = ls[n]
        if not 1 < len(line) <= 256 or set(p.ids(line[: len(stub)])) != set(stub):
            continue
        if not any(c.isalpha() for w in line[: len(stub)] for c in w.t):
            continue
        recorded = {i for c in cells for i in c.get("words", [])}
        if not set(p.ids(line)).issubset(recorded):
            continue
        if not any(c.isdecimal() for w in line[len(stub) :] for c in w.t):
            continue
        if n in out:
            return {}
        out[n] = (row["row"], line[: len(stub)], line[len(stub) :])
    return out


def printed(page, ls, first, y, em, rails):
    """A complete vertical grid with an independently observable leaf tier."""
    active = rulings.cuts([x for x, a, b in rails if a < y < b], 0.1 * em)
    if not 4 <= len(active) <= p.MAX_COLS + 2:
        return None
    # One stub cell to the left. Confirm all visible leaves by rule traversal.
    edges = active[1:]
    xs = [(start + r) / 2 for start, r in pairwise(edges)]
    if min(r - start for start, r in pairwise(edges)) < em:
        return None
    result = rulings.printed(page, ls, first, xs, em, y, -1)
    if not result:
        return None
    _, paths, head = result
    lookup = {w.i: w for row in ls[max(0, first - 14) : first] for w in row}
    return Model(
        [[[lookup[k] for k in group] for group in path] for path in paths],
        edges,
        head,
        "printed",
        [],
    )


def spans(page, ls, first, y, em, stub):
    # Seek a set of grouped underlines with a separate body separator.
    rules = [
        r
        for r in page["rules"]
        if r["w"] > em * 2 and r["h"] < 0.5 * em and y - 12 * em < r["y"] < y
    ]
    if not 3 <= len(rules) <= 256:
        return None
    levels = rulings.cuts([r["y"] for r in rules], 0.14 * em)

    def layer(pos):
        return sorted((r["x"], r["x"] + r["w"]) for r in rules if abs(r["y"] - pos) <= 0.14 * em)

    for top in reversed(levels[:-1]):
        bars = [(a, b) for a, b in layer(top) if a > stub[-1].r]
        if not 2 <= len(bars) <= p.MAX_COLS:
            continue
        gaps = [c - b for (_, b), (c, _) in pairwise(bars)]
        if min(gaps) < 0 or max(gaps) > 2 * em:
            continue
        bases = [
            q
            for q in levels
            if q > top + em * 0.7 and any(a <= bars[0][0] and b >= bars[-1][1] for a, b in layer(q))
        ]
        if not bases:
            continue
        base = min(bases)
        mask = [
            (n, row, median(w.y for w in row))
            for n, row in enumerate(ls[max(0, first - 14) : first], max(0, first - 14))
            if row[-1].r > bars[0][0]
        ]
        above = [(n, row) for n, row, cy in mask if top - 4 * em < cy < top]
        below = [row for _, row, cy in mask if top < cy < base]
        if not above or len(below) != 1:
            continue
        head, parents = above[-1]
        leaves = below[0]
        if len(leaves) > 256 or len(parents) > 256:
            continue
        borders = (
            [bars[0][0] - median(gaps) / 2]
            + [(b + c) / 2 for (_, b), (c, _) in pairwise(bars)]
            + [bars[-1][1] + median(gaps) / 2]
        )
        paths = []
        edges = borders[:1]
        for a, b in pairwise(borders):
            par = [w for w in parents if a <= w.x < b]
            leaf = [w for w in leaves if a <= w.x < b]
            if not par or not leaf or any(w.left < a or w.r > b for w in par + leaf):
                break
            if abs((par[0].left + par[-1].r - a - b) / 2) > 0.17 * (b - a):
                break
            groups = p.fragments(leaf, em)
            fit = solve(a, b, centers(groups))
            if not fit or min(r - start for start, r in pairwise(fit)) < em * 2:
                break
            if any(
                g[0].left < start or g[-1].r > r
                for g, (start, r) in zip(groups, pairwise(fit), strict=True)
            ):
                break
            edges.extend(fit[1:])
            paths.extend([[par, g] for g in groups])
        else:
            if len(bars) < len(paths) <= p.MAX_COLS:
                return Model(paths, edges, head, "spans", bars)
    return None


def years(native, rows, ls, first, em):
    """Align distinct fiscal periods with observed digit lanes.

    An intervening section title may separate the years from the first
    numeric row. Require monotone periods, table provenance and repeated
    full digit vectors. Reject mixed or stacked column groups.
    """
    refs = {i for r in native["records"] for c in r["cells"] for i in c.get("words", [])}
    for head in range(first - 1, max(-1, first - 8), -1):
        line = ls[head]
        periods = [w for w in line if p.YEAR.fullmatch(w.t)]
        if len(periods) < 2:
            if any(p.parse(w.t) and p.parse(w.t)[0] is not None for w in line):
                return None
            continue
        if not set(p.ids(periods)).issubset(refs) or len(periods) > 12:
            return None
        if any(w.left >= periods[0].left and w not in periods for w in line):
            return None
        values = [int(w.t[:4]) for w in periods]
        if not (all(a < b for a, b in pairwise(values)) or all(a > b for a, b in pairwise(values))):
            return None
        if head:
            prev = ls[head - 1]
            if (
                periods[0].y - prev[0].y < 4 * em
                and len(p.fragments([w for w in prev if w.x >= periods[0].left - em], em)) >= 2
            ):
                return None
        anchors = [w.x for w in periods]
        pitch = min(b - a for a, b in pairwise(anchors))
        if pitch < 3 * em:
            return None
        dense = []
        for _, _, body in rows.values():
            digits = [w for w in body if any(c.isdecimal() for c in w.t)]
            if len(digits) == len(anchors) and all(
                abs(w.x - x) < 0.4 * pitch for w, x in zip(digits, anchors, strict=True)
            ):
                dense.append(digits)
        if len(dense) < 3:
            return None
        # A common offset between headings and numeric bodies is normal
        # when a centered year names a right-aligned monetary column.
        centers_ = [median(w.x for w in col) for col in zip(*dense, strict=True)]
        widths = [b - a for a, b in pairwise(centers_)]
        if min(widths) < pitch * 0.65:
            return None
        edges = (
            [centers_[0] - widths[0] / 2]
            + [(a + b) / 2 for a, b in pairwise(centers_)]
            + [centers_[-1] + widths[-1] / 2]
        )
        if not all(
            a <= w.left and w.r <= b for w, (a, b) in zip(periods, pairwise(edges), strict=True)
        ):
            return None
        return Model([[[w]] for w in periods], edges, head, "annual", [])
    return None


def simple(page, native, rows, ls, first, em, rails):
    """Single-tier headers confirmed by the native table membership.

    Titles with several tiers require a parent proof. A printed body
    grid is sufficient on its own. Two horizontal rules ending on the same
    edge also make centered fields solvable, with an independent check
    on the inferred first edge. Without this evidence mark uncertain
    dividers and require a wide empty band around each loose sign.
    """
    if native["header_rows"] != 1 or first < 1:
        return None
    ids = {
        i
        for r in native["records"]
        if r["role"] == "header"
        for c in r["cells"]
        for i in c.get("words", [])
    }
    if not ids:
        return None
    head = first - 1
    row = ls[head]
    if len(row) > 256 or not set(p.ids(row)).issubset(ids):
        return None
    _, stub, body = rows[first]
    cut = max(label[-1].r for _, label, _ in rows.values())
    words = [w for w in row if w.left > cut]
    groups = p.fragments(words, em)
    if not 2 <= len(groups) <= p.MAX_COLS:
        return None
    titles = [p.text(g) for g in groups]
    if not all(any(c.isalpha() for c in s) or p.YEAR.fullmatch(s) for s in titles):
        return None
    if any(w.i not in ids for w in words):
        return None
    x = centers(groups)
    pitch = min(b - a for a, b in pairwise(x))
    if pitch < 3 * em:
        return None
    y = median(w.y for w in body)
    top = median(w.y for w in row)
    if y - top > 6 * em:
        return None
    # A higher spread of captions might be a missing grouping level.
    if head:
        prev = ls[head - 1]
        higher = p.fragments([w for w in prev if w.x > cut], em)
        if top - prev[0].y < 4 * em and len(higher) >= 2:
            return None
    paths = [[g] for g in groups]
    active = rulings.cuts([v for v, a, b in rails if a < y < b], 0.1 * em)
    edges = rulings.cells(active, x)
    if edges and all(
        a <= g[0].left and b >= g[-1].r for g, (a, b) in zip(groups, pairwise(edges), strict=True)
    ):
        return Model(paths, edges, head, "printed", [])
    bottom = median(w.y for w in rows[max(rows)][2])
    top_ends = [
        r["x"] + r["w"]
        for r in page["rules"]
        if top < r["y"] < y and r["x"] <= x[0] and r["x"] + r["w"] > x[-1] and r["w"] > r["h"]
    ]
    baseline = [
        (r["x"], r["x"] + r["w"])
        for r in page["rules"]
        if bottom < r["y"] < bottom + 3 * em
        and cut < r["x"] < x[0]
        and r["x"] + r["w"] > x[-1]
        and r["w"] > r["h"]
    ]
    if len(baseline) == 1:
        a, b = baseline[0]
        if any(abs(v - b) < em * 0.2 for v in top_ends):
            fit = solve(a, b, x)
            if fit and all(
                abs((lft + rgt) / 2 - mid) < 0.25 * em
                for (lft, rgt), mid in zip(pairwise(fit), x, strict=True)
            ):
                return Model(paths, fit, head, "endpoints", baseline)
    # With header anchors alone keep only well-separated words.
    edges = (
        [x[0] - (x[1] - x[0]) / 2]
        + [(a + b) / 2 for a, b in pairwise(x)]
        + [x[-1] + (x[-1] - x[-2]) / 2]
    )
    if edges[0] <= cut:
        return None
    return Model(paths, edges, head, "open", [])


def decode(body, edges, limits, em):
    """Re-lex all the source words in each lane, including standalone marks."""
    fields = [[] for _ in range(len(edges) - 1)]
    for w in body:
        k = bisect_right(edges, w.x) - 1
        if k < 0 or k >= len(fields) or w.left < edges[k] or w.r > edges[k + 1]:
            return None
        fields[k].append(w)
    slots = []
    for words in fields:
        if not words:
            slots.append(None)
            continue
        if sum(any(c.isdecimal() for c in w.t) for w in words) > 1:
            return None
        if any(words[0].x < x < words[-1].x for x in limits):
            return None
        raw = "".join(w.t for w in words)
        pair = p.parse(raw)
        if not pair:
            return None
        slots.append(p.Entry(words, *pair))
    return slots


def proposals(page, native, ls, which, rails):
    rows = witnesses(native, ls, which)
    if len(rows) < 2:
        return
    first = min(rows)
    _, stub, amounts = rows[first]
    em = median(w.em for w in amounts)
    y = median(w.y for w in amounts)
    group = hierarchy.centered(rows, ls, first, em)
    for model in (
        spans(page, ls, first, y, em, stub),
        Model(*group, "centered", []) if group else None,
        printed(page, ls, first, y, em, rails),
        years(native, rows, ls, first, em),
        simple(page, native, rows, ls, first, em, rails),
    ):
        if not model:
            continue
        columns = [[p.text(group) for group in path] for path in model.paths]
        if len({tuple(s.casefold() for s in path) for path in columns}) != len(columns):
            continue
        title, unit, context = p.context(ls, model.head)
        data = []
        held = []
        suffix = []
        support = [0] * len(columns)
        for _n, (idx, label, body) in sorted(rows.items()):
            cy = median(w.y for w in body)
            limits = rulings.cuts([x for x, a, b in rails if a < cy < b], 0.1 * em)
            printed_edges = rulings.cells(limits, model.centers)
            edges = printed_edges or model.edges
            if label[-1].r >= edges[0] or (not printed_edges and model.method == "printed"):
                held.append(p.ids(body))
                continue
            if model.method in ("open", "annual", "centered") and not printed_edges:
                if any(
                    w.t.translate(p.NEG) in ("-", "+")
                    and min(abs(w.x - v) for v in edges)
                    < min(em * 1.5, min(b - a for a, b in pairwise(edges)) * 0.16)
                    for w in body
                ):
                    held.append(p.ids(body))
                    continue
            slots = decode(body, edges, limits, em)
            if slots is None:
                held.append(p.ids(body))
                continue
            for j, entry in enumerate(slots):
                if entry and entry.amount is not None:
                    support[j] += 1
                    if entry.tokens[-1].t.translate(p.NEG).endswith(("-", "+")):
                        suffix.append(p.ids(entry.tokens))
            data.append(
                dict(
                    label=p.text(label),
                    ordinal_word_ids=[],
                    prefix="",
                    joined_stub=False,
                    bounded=bool(printed_edges),
                    label_word_ids=p.ids(label),
                    native_row=idx,
                    edges=edges,
                    values=[v.amount if v else None for v in slots],
                    formats=[v.style if v else None for v in slots],
                    word_ids=[p.ids(v.tokens) if v else [] for v in slots],
                )
            )
        if len(data) < 2 or min(support) < 1 or sum(support) < 2 * len(columns):
            continue
        if len({r["label"].casefold() for r in data}) != len(data):
            continue
        used = {r["native_row"] for r in data}
        for record in native["records"]:
            if record["row"] in used or record["role"] == "header":
                continue
            digits = [
                i
                for c in record["cells"]
                for i in c.get("words", [])
                if any(x.isdecimal() for x in page["words"][i]["text"])
            ]
            if digits:
                held.append(digits)
        review = ["experimental", "native_rows"]
        if held:
            review.append("unassigned_operand")
        if suffix:
            review.append("trailing_sign")
        if model.method != "printed":
            review.append("inferred_edges")
        yield dict(
            held_word_ids=held,
            suffix_sign_ids=suffix,
            page=page["number"],
            title=title,
            unit=unit,
            context_word_ids=context,
            columns=columns,
            header_word_ids=[[p.ids(g) for g in path] for path in model.paths],
            rows=data,
            positions=model.centers,
            header_page=page["number"],
            review=review,
            reconstruction=dict(method=model.method, element=native["element"], bars=model.bands),
        )
        return
