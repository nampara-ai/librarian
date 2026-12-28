"""Verify monthly heading intervals using the ordering of calendar months."""

import re
from itertools import pairwise
from statistics import median

import physical as p

# English full and abbreviated month names. Keep their original spelling.
MONTHS = {
    part: n
    for n, m in enumerate(
        "january february march april may june july august september october november december".split()
    )
    for part in (m, m[:3])
}
MONTHS["sept"] = 8


def number(text):
    match = re.fullmatch(r"([a-z]+)\.?(?:[pr])?", text.casefold())
    if not match:
        return None
    key = match[1]
    if key in MONTHS:
        return MONTHS[key]
    return MONTHS.get(key[:-1]) if key.endswith(("r", "p")) else None


def quarter(text):
    s = text.casefold().strip().replace(" ", "")
    return {
        part: n
        for n, roman in enumerate(("i", "ii", "iii", "iv"))
        for part in (roman, f"q{n + 1}", f"{n + 1}q")
    }.get(s)


def bind(months, years, decode=number, cycle=12):
    """Every calendar run must have a distinct, printed and centered year."""
    if not 3 <= len(months) <= p.MAX_COLS or not years:
        return None
    series = [decode(w.t) for w in months]
    if any(x is None for x in series) or any((b - a) % cycle != 1 for a, b in pairwise(series)):
        return None
    starts = [0] + [j for j, m in enumerate(series) if j and m == 0]
    if len(years) != len(starts) or not all(p.YEAR.fullmatch(w.t) for w in years):
        return None
    if any(int(b.t[:4]) - int(a.t[:4]) != 1 for a, b in pairwise(years)):
        return None
    steps = [b.x - a.x for a, b in pairwise(months)]
    pitch = median(steps)
    if pitch <= 0 or min(steps) < pitch * 0.65 or max(steps) > pitch * 1.4:
        return None
    out = []
    for year, i, j in zip(years, starts, starts[1:] + [len(months)], strict=True):
        center = (months[i].x + months[j - 1].x) / 2
        if abs(year.x - center) > 0.4 * pitch or not 0 < months[i].y - year.y < 4 * months[i].em:
            return None
        out.extend([year] * (j - i))
    return out


def validate(t, ls, which, stats, decode=number, cycle=12):
    # Require at least three exact consecutive period references that the
    # physical reader has already assigned to adjacent numeric lanes.
    if len(t["rows"]) < 3 or t["page"] != t["header_page"]:
        return
    lookup = {w.i: w for line in ls for w in line}
    found = []
    for j, levels in enumerate(t["header_word_ids"]):
        group = [lookup[i] for g in levels for i in g if decode(lookup[i].t) is not None]
        if len(group) == 1:
            found.append((j, group[0]))
    if len(found) < 3 or any(b[0] != a[0] + 1 for a, b in pairwise(found)):
        return
    months = [w for j, w in found]
    lines = {which[w.i] for w in months}
    if len(lines) != 1:
        return
    line = lines.pop()
    if not line or [w for w in ls[line] if decode(w.t) is not None] != months:
        return
    pitch = median(b.x - a.x for a, b in pairwise(months))
    if any(abs(t["positions"][j] - w.x) > 0.5 * pitch for j, w in found):
        return
    years = [
        w
        for w in ls[line - 1]
        if p.YEAR.fullmatch(w.t) and months[0].x - pitch / 2 < w.x < months[-1].x + pitch / 2
    ]
    assigned = bind(months, years, decode, cycle)
    if not assigned:
        return
    changes = []
    for (j, w), year in zip(found, assigned, strict=True):
        groups = t["header_word_ids"][j]
        ids = [i for g in groups for i in g]
        # Keep all shared context, terminal spelling and its citations.
        # Add only an absent printed year. Never override a conflict.
        prior = [k for k in ids if p.YEAR.fullmatch(lookup[k].t)]
        if prior:
            if prior != [year.i]:
                return
            continue
        idx = next(k for k, g in enumerate(groups) if w.i in g)
        changes.append((j, idx, year))
    if changes:
        for j, idx, year in changes:
            t["header_word_ids"][j].insert(idx, [year.i])
            t["columns"][j].insert(idx, year.t)
        t["review"].append("calendar_heading")
        stats["year_links"] += len(changes)
