"""Certify omitted cells using redundant printed structure on the same page."""

from copy import deepcopy
from itertools import pairwise
from statistics import median

from evidence import bridge, p
from safety import check_rows


def inserted(row):
    return dict(
        label=p.text(row.label),
        label_word_ids=p.ids(row.label),
        prefix="",
        ordinal_word_ids=[],
        joined_stub=True,
        bounded=False,
        physical_line=row.index,
        values=[v.amount for v in row.values],
        formats=[v.style for v in row.values],
        word_ids=[p.ids(v.tokens) for v in row.values],
    )


def centered(ls, i):
    """Separate left and right halves on opposite sides of the number line."""
    if not 0 < i < len(ls) - 1:
        return None
    above, mid, below = ls[i - 1 : i + 2]
    y = median(w.y for w in mid)
    if len(mid) < 2 or any(p.parse(w.t) is None for w in mid):
        return None
    em = median(w.em for w in mid)
    if any(abs(w.y - y) > 1.15 * em for w in above + below):
        return None
    if not all(any(c.isalpha() for c in p.text(strip)) for strip in [above, below]):
        return None
    if any(
        w.t.endswith(":") or w.t.translate(p.NEG) in ("-", "+", "(", ")", *p.CURRENCY)
        for w in above + below
    ):
        return None
    return above, mid, below


def fill_centered(table, ls, which, lookup, edges, index_cut):
    """Fill one complete, bracketed, physically printed missing row at a time."""
    size = len(edges) - 1
    prior = table["rows"]
    rows = []
    for r, s in pairwise(prior):
        rows.append(r)
        if int(s["prefix"]) - int(r["prefix"]) != 2:
            continue
        lo = which[r["mirror_word_ids"][0]]
        hi = which[s["ordinal_word_ids"][0]]
        if hi - lo != 4:
            continue
        bundle = centered(ls, lo + 2)
        if not bundle:
            continue
        top, mid, bot = bundle
        words = top + mid + bot
        first = [w for w in words if w.r < index_cut]
        last = [w for w in words if w.left > edges[-1]]
        if (
            len(first) != 1
            or len(last) != 1
            or first[0].t != last[0].t
            or first[0].t != str(int(r["prefix"]) + 1)
        ):
            continue
        label = [w for w in words if index_cut < w.x < edges[0]]
        body = [w for w in mid if edges[0] < w.x < edges[-1]]
        if len(body) != size or len(label) + size + 2 != len(words):
            continue
        if any(w.left <= a or w.r >= b for w, (a, b) in zip(body, pairwise(edges), strict=True)):
            continue
        if any(p.parse(w.t)[0] is None for w in body):
            continue
        row = inserted(
            p.Row(lo + 2, body[0].y, label, [p.Entry([w], *p.parse(w.t)) for w in body], body[0].em)
        )
        row.update(prefix=first[0].t, ordinal_word_ids=p.ids(first), mirror_word_ids=p.ids(last))
        rows.append(row)
    table["rows"] = rows + prior[-1:]


def annual(t, ls, which, lookup, rails, stats, page_rules):
    """Cross-check a complete annual run against printed year stations."""
    if t["header_page"] != t["page"] or "election" in t or len(t["rows"]) < 4:
        return None
    if {
        "ambiguous_sign",
        "reread_support",
        "reread_values",
        "incomplete_heading",
        "repeated_heading",
    } & set(t["review"]):
        return None
    dates = [
        [lookup[i] for g in path for i in g if p.YEAR.fullmatch(lookup[i].t)]
        for path in t["header_word_ids"]
    ]
    if len(dates) < 2 or any(len(d) != 1 for d in dates):
        return None
    years = [d[0] for d in dates]
    if len({which[w.i] for w in years}) != 1:
        return None
    seq = [int(w.t[:4]) for w in years]
    if not all(abs(a - b) == 1 for a, b in pairwise(seq)) or len(set(seq)) != len(seq):
        return None
    pitch = min(b.x - a.x for a, b in pairwise(years))
    if pitch < 3 * median(w.em for w in years):
        return None
    if len(rails) * len(years) * len(t["rows"]) > 2_000_000:
        return None
    keys = [{which[i] for group in r["word_ids"] for i in group} for r in t["rows"]]
    if any(len(k) != 1 for k in keys):
        return None
    loc = [k.pop() for k in keys]
    if any(a >= b for a, b in pairwise(loc)):
        return None
    rows = deepcopy(t["rows"])
    held = {tuple(g) for g in t["held_word_ids"]}
    restored = []
    edited = 0

    def safe(group):
        label, values = group
        if not all(
            abs(v.tokens[-1].x - w.x) < pitch / 2 for v, w in zip(values, years, strict=True)
        ):
            return False
        extents = [(v.left, v.r) for v in values]
        return check_rows(
            [(0, label, values, None)], [w.x for w in years], extents, lookup, rails, set()
        )

    for k, (line, r) in enumerate(zip(loc, rows, strict=True)):
        parts = bridge.annual.complete(ls[line], years)
        if not parts:
            continue
        label, values = parts
        if not all(v.amount is not None for v in values):
            continue
        if any(
            old is not None and (v.amount != old or p.ids(v.tokens) != ii)
            for old, v, ii in zip(r["values"], values, r["word_ids"], strict=True)
        ):
            continue
        if any(v.tokens[-1].t.translate(p.NEG).endswith(("-", "+")) for v in values):
            continue
        if not safe(parts):
            continue
        if None in r["values"] and r["label_word_ids"] == p.ids(label):
            # Require a repeated, explicit and consistent currency in
            # each slot and an exact prior hold on each omitted pair.
            if not all(
                len(v.tokens) == 2 and v.style in p.CURRENCY and v.style == values[0].style
                for v in values
            ):
                continue
            if any(
                old is None and tuple(p.ids(v.tokens)) not in held
                for old, v in zip(r["values"], values, strict=True)
            ):
                continue
            for j, v in enumerate(values):
                if r["values"][j] is None:
                    r["word_ids"][j] = p.ids(v.tokens)
                    r["values"][j] = v.amount
                    r["formats"][j] = v.style
                    restored.append(p.ids(v.tokens))
        if not k or line - loc[k - 1] != 2:
            continue
        prev = ls[line - 1]
        if (
            not prev
            or prev[-1].r >= years[0].left
            or any(w.t.translate(p.NEG) in ("+", "-", "(", ")") for w in prev)
        ):
            continue
        prior = r["label_word_ids"]
        if prev[-1].t.endswith(":") and prior == p.ids(prev + label):
            r.update(
                label=p.text(label),
                label_word_ids=p.ids(label),
                section_word_ids=p.ids(prev),
                joined_stub=False,
            )
            edited += 1
        elif (
            prior == p.ids(label)
            and label[0].t[0].islower()
            and not prev[-1].t.endswith((".", ":"))
            and not any(p.parse(w.t) is not None for w in prev)
            and prev[-1].r - prev[0].left > 0.5 * (years[0].left - prev[0].left)
            and label[0].y - prev[0].y < 2 * label[0].em
        ):
            r.update(
                label=p.text(prev + label), label_word_ids=p.ids(prev + label), joined_stub=True
            )
            edited += 1
    # One displaced intact core. Require matching year and peer
    # positions, an empty slot and no competing digit row nearby.
    for k, line in enumerate(loc):
        r = rows[k]
        if not 0 < k < len(loc) - 1 or r["values"].count(None) != 1 or len(years) < 3:
            continue
        j = r["values"].index(None)
        candidates = []
        y = median(w.y for w in ls[line])
        for n in (line - 1, line + 1):
            if len(ls[n]) != 1:
                continue
            w = ls[n][0]
            pair = p.parse(w.t)
            if not pair or not pair[0] or pair[1] != "amount" or abs(w.y - y) > 0.75 * w.em:
                continue
            if abs(w.x - years[j].x) >= pitch / 2:
                continue
            rights = [lookup[s["word_ids"][j][-1]].r for s in rows if s["values"][j] is not None]
            if len(rights) < 3 or abs(w.r - median(rights)) > w.em:
                continue
            if any(
                abs(w.y - median(v.y for v in ls[z])) < abs(w.y - y) + 0.2 * w.em
                for z in [loc[k - 1], loc[k + 1]]
            ):
                continue
            if any(
                v["x"] < w.x < v["x"] + v["w"] and min(y, w.y) < v["y"] < max(y, w.y)
                for v in page_rules
            ):
                continue
            candidates.append((w, pair))
        if len(candidates) != 1:
            continue
        w, pair = candidates[0]
        nearby = sorted(ls[line] + [w], key=lambda z: z.left)
        part = bridge.annual.complete(nearby, years)
        if not part or p.ids(part[0]) != r["label_word_ids"] or not safe(part):
            continue
        if any(
            (p.ids(v.tokens) != r["word_ids"][q] if q != j else p.ids(v.tokens) != [w.i])
            for q, v in enumerate(part[1])
        ):
            continue
        r["word_ids"][j] = [w.i]
        r["values"][j], r["formats"][j] = pair
        edited += 1
        stats["displaced_core"] += 1
    for k in range(len(loc) - 1, 0, -1):
        if loc[k] - loc[k - 1] != 4:
            continue
        i = loc[k] - 2
        block = centered(ls, i)
        if not block:
            continue
        top, mid, bot = block
        if max(w.r for w in top + bot) >= years[0].left or len(mid) != len(years):
            continue
        if any(p.parse(w.t)[0] is None for w in mid):
            continue
        if any(set(p.ids(top + mid + bot)) & set(r["label_word_ids"]) for r in rows):
            continue
        cells = [p.Entry([w], *p.parse(w.t)) for w in mid]
        if not safe((top + bot, cells)):
            continue
        rows.insert(k, inserted(p.Row(i, mid[0].y, top + bot, cells, mid[0].em)))
        edited += 1
    if not restored and not edited:
        return None
    stats["verified_currency"] += len(restored)
    stats["verified_stubs"] += edited
    return dict(t, rows=rows, review=t["review"] + ["annual_review"], reverified_word_ids=restored)
