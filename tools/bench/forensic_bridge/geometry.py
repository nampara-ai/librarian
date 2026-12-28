"""Constrain an amount grid with native row witnesses and printed heading spans."""

from bisect import bisect_right
from dataclasses import dataclass
from itertools import pairwise
from statistics import median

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
    for model in (printed(page, ls, first, y, em, rails), spans(page, ls, first, y, em, stub)):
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
        if model.method == "spans":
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
