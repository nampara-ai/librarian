"""Read aligned financial schedules from native page coordinates.

Every value and every header level points back to the words it consumes.
This module has no dependency on a corpus, answer key, or accounting identities.
"""

import re
from bisect import bisect_right
from collections import Counter
from dataclasses import dataclass
from itertools import pairwise
from math import isfinite
from statistics import median

import rulings

NUMBER = re.compile(
    r"(?P<sign>[-+]?)(?P<body>(?:[0-9]{1,3}(?:,[0-9]{3})+|[0-9]+)(?:\.[0-9]+)?|\.[0-9]+)(?P<pct>%?)"
)
CURRENCY = "$€£¥₹"
MISSING = {"...", "…", "n.a.", "N/A", "n/a"}
NEG = str.maketrans("−﹣－", "---")
SCALE = re.compile(
    r"\b(?:thousands?|millions?|billions?|trillions?|percent(?:age)?|dollars?|euros?|units?|USD|EUR|GBP|JPY|CAD|AUD)\b",
    re.I,
)
PAGE = re.compile(r"\bpage\s+\d+(?:\s*(?:of|/)\s*\d+)?\s*$", re.I)
CONT = re.compile(r"\(?\bcont(?:inued|['’]d)\b\)?", re.I)
YEAR = re.compile(r"(?:19|20)\d\d[rp]?\Z", re.I)
MAX_WORDS = 20000
MAX_ROWS = 1500
MAX_COLS = 64


@dataclass(frozen=True, slots=True)
class W:
    i: int
    t: str
    left: float
    r: float
    y: float
    em: float

    @property
    def x(self):
        return (self.left + self.r) * 0.5


def text(words):
    return " ".join(w.t for w in words)


def ids(words):
    return [w.i for w in words]


def lines(page):
    points = []
    for i, w in enumerate(page["words"]):
        b = w["bbox"]
        t = w["text"].strip()
        if not t:
            continue
        size = w.get("size") or b["h"]
        if (
            not all(
                isfinite(k) and abs(k) < 1e7 for k in (*[b[s] for s in ("x", "y", "w", "h")], size)
            )
            or size <= 0
            or min(b["w"], b["h"]) < 0
        ):
            raise ValueError("Invalid coordinate")
        points.append(W(i, t, b["x"], b["x"] + b["w"], b["y"] + b["h"] / 2, size))
    result = []
    # Anchor to the first center. Chaining pairs of near neighbors can fuse rows.
    for w in sorted(points, key=lambda q: (q.y, q.left, q.i)):
        if (
            not result
            or w.y - result[-1][-1].y > 0.32 * max(w.em, result[-1][-1].em)
            or w.y - result[-1][0].y > 0.62 * max(w.em, result[-1][0].em)
        ):
            result.append([])
        result[-1].append(w)
    return [sorted(row, key=lambda q: (q.left, q.i)) for row in result]


def parse(s):
    if len(s) > 64:
        return None
    s = s.translate(NEG)
    if re.fullmatch(r"[-\u2013\u2014]{1,4}", s):
        return None, None
    if s in MISSING or re.fullmatch(r"[.·…]{2,}|\(\*{1,4}\)|\*{1,4}", s):
        return (None, None)
    symbol = ""
    if s and s[0] in CURRENCY:
        symbol, s = s[0], s[1:]
    parens = s.startswith("(") and s.endswith(")")
    if parens:
        s = s[1:-1]
    if parens and s.startswith(("-", "+")):
        return None
    lead = ""
    if s.endswith(("-", "+")):
        if parens or s.startswith(("-", "+")):
            return None
        lead, s = s[-1], s[:-1]
    elif s.startswith(("-", "+")):
        lead, s = s[0], s[1:]
    if s and s[0] in CURRENCY and not symbol:
        symbol, s = s[0], s[1:]
    m = NUMBER.fullmatch(s)
    if not m or m["sign"] or (m["pct"] and symbol):
        return None
    d = m["body"].replace(",", "")
    if d.startswith("."):
        d = "0" + d
    return (
        ("-" if parens or lead == "-" else "") + d,
        "percent" if m["pct"] else symbol or "amount",
    )


@dataclass(slots=True)
class Entry:
    tokens: list
    amount: str | None
    style: str | None

    @property
    def left(self):
        return self.tokens[0].left

    @property
    def r(self):
        return self.tokens[-1].r

    @property
    def x(self):
        return (self.left + self.r) / 2


@dataclass(slots=True)
class Row:
    index: int
    y: float
    label: list
    values: list
    em: float
    bounded: bool = False


def tail(words, index):
    n = len(words)
    if n < 2 or n > 256:
        return None
    vals = []
    while n and len(vals) <= MAX_COLS:
        # Raised note markers before an amount are not a numeric column.
        if (
            vals
            and words[n - 1].t.isdigit()
            and len(words[n - 1].t) <= 3
            and words[n - 1].em < 0.8 * vals[-1].tokens[0].em
            and words[n - 1].y < vals[-1].tokens[0].y
            and 0 <= vals[-1].left - words[n - 1].r < vals[-1].tokens[0].em * 0.55
        ):
            n -= 1
            continue
        j = n - 1
        s = words[j].t
        if (
            s in ("%", ")")
            and j
            and words[j].left - words[j - 1].r < (1.5 if s == ")" else 1) * words[j].em
        ):
            j -= 1
            s = words[j].t + s
        while j and words[j - 1].t.translate(NEG) in (
            "-",
            "+",
            "(",
            "$",
            "€",
            "£",
            "¥",
            "₹",
            "($",
            "$(",
            "-$",
        ):
            before = words[j - 1]
            if before.t.translate(NEG) in ("-", "+") and parse(s) == (None, None):
                break
            if words[j].left - before.r > 6.0 * words[j].em:
                break
            j -= 1
            s = before.t + s
        # A small raised digit adjacent to the stub can be an annotation.
        # Keep it with that printed label rather than making a new column.
        if (
            vals
            and j
            and s.isdigit()
            and len(s) <= 3
            and words[j].em < 0.8 * words[j - 1].em
            and words[j].left - words[j - 1].r < 0.65 * words[j - 1].em
            and words[j].y < words[j - 1].y
        ):
            break
        val = parse(s)
        if val is None:
            break
        vals.append(Entry(words[j:n], *val))
        n = j
    if not vals or len(vals) > MAX_COLS or not n:
        return None
    label = words[:n]
    if not any(c.isalpha() for w in label for c in w.t):
        return None
    if label[-1].t in ("-", "+", "−", "(", "–", "—") or label[-1].t in CURRENCY:
        return None
    if all(v.amount is None or YEAR.fullmatch(v.amount) for v in vals):
        return None
    vals.reverse()
    return Row(
        index, median(w.y for w in words), label, vals, median(v.tokens[-1].em for v in vals)
    )


def bands(rows, ls):
    current = []
    for row in rows:
        if current:
            prev = current[-1]
            gap = row.y - prev.y
            em = max(row.em, prev.em)
            aside = ls[prev.index + 1 : row.index]
            reset = gap > 6 * em or any(
                sum(w.left > min(prev.values[0].x, row.values[0].x) - em for w in line) >= 2
                and (
                    sum(bool(YEAR.fullmatch(w.t)) for w in line) >= 2
                    or (
                        line[0].left > min(prev.values[0].x, row.values[0].x) - em
                        and sum(any(c.isalpha() for c in w.t) for w in line) >= 2
                    )
                )
                for line in aside
            )
            if reset:
                yield current
                current = []
        current.append(row)
    if current:
        yield current


def partition(row, words, rails, anchors):
    """Assign separate signs and blanks by full PRINTED cell before lexing.

    Require evidence at the row's own height for every intervening rule.
    The anchor locations come from the repeated body grid. A mark on an
    edge and an unsigned digit in the next cell must never fuse.
    """
    active = rulings.cuts([x for x, a, b in rails if a < row.y < b], 0.1 * row.em)
    edges = rulings.cells(active, anchors)
    if not edges:
        return None
    fields = [[] for _ in anchors]
    stub = []
    for w in words:
        pos = bisect_right(edges, w.x) - 1
        if pos < 0:
            if w.r > edges[0]:
                return None
            stub.append(w)
            continue
        if pos >= len(fields) or w.left < edges[pos] or w.r > edges[pos + 1]:
            return None
        fields[pos].append(w)
    if not any(any(c.isalpha() for c in w.t) for w in stub):
        return None
    out = []
    for field in fields:
        if not field:
            out.append(None)
            continue
        if sum(any(c.isdigit() for c in w.t) for w in field) > 1:
            return None
        raw = "".join(w.t for w in field)
        pair = parse(raw)
        if pair is None:
            return None
        out.append(Entry(field, *pair))
    return Row(row.index, row.y, stub, [v for v in out if v], row.em, True), out


def digit_grid(rows, ls, rails):
    """Require independent digit alignment before interpreting loose marks.

    A repeated dash has geometry too. It cannot seed a financial column.
    Use a complete, repeated block of numeric cores, then test all the
    words in each lane against that position and the visible dividers.
    """
    bodies = [
        [w for v in row.values for w in v.tokens if any(c.isdecimal() for c in w.t)] for row in rows
    ]
    width = max(map(len, bodies), default=0)
    dense = [words for words in bodies if len(words) == width]
    if width < 2 or width > MAX_COLS or len(dense) < 2:
        return None
    em = median(row.em for row in rows)
    anchors = [median(w.x for w in col) for col in zip(*dense, strict=True)]
    pitch = min(b - a for a, b in pairwise(anchors))
    if pitch < 4 * em:
        return None
    limit = min(pitch / 5, 1.5 * em)
    if any(abs(w.x - x) > limit for words in dense for x, w in zip(anchors, words, strict=True)):
        return None
    # Rule out another numeric lane on sparse lines. Require a unique
    # digit location even when the number of marks would suggest more.
    cuts = [(a + b) / 2 for a, b in pairwise(anchors)]
    chosen = []
    for row, digits in zip(rows, bodies, strict=True):
        indices = [bisect_right(cuts, w.x) for w in digits]
        if len(set(indices)) != len(digits) or any(
            abs(w.x - anchors[k]) > limit for k, w in zip(indices, digits, strict=True)
        ):
            return None
        bounded = partition(row, ls[row.index], rails, anchors) if rails else None
        if bounded:
            chosen.append(bounded)
            continue
        if any(
            v.amount is None and not any(abs(v.x - x) < pitch * 0.45 for x in anchors)
            for v in row.values
        ):
            return None
        body = [w for v in row.values for w in v.tokens]
        fields = [[] for _ in anchors]
        for w in body:
            k = bisect_right(cuts, w.x)
            if (k and w.left <= cuts[k - 1]) or (k + 1 < width and w.r >= cuts[k]):
                return None
            fields[k].append(w)
        slots = []
        for x, field in zip(anchors, fields, strict=True):
            if not field:
                slots.append(None)
                continue
            pair = parse("".join(w.t for w in field))
            if pair is None:
                return None
            # Never join across a partial border or a wide empty span.
            if any(b.left - a.r > 1.5 * em for a, b in pairwise(field)) or any(
                field[0].x < rail < field[-1].x and top < row.y < bottom
                for rail, top, bottom in rails
            ):
                return None
            if pair[0] is None and abs(field[0].x - x) > limit:
                return None
            slots.append(Entry(field, *pair))
        chosen.append((Row(row.index, row.y, row.label, [v for v in slots if v], row.em), slots))
    return chosen, anchors, em


def clusters(rows, ls, rails):
    if any(
        w.t.translate(NEG) in ("-", "+", ")")
        and 0 <= w.left - a.r <= 1.5 * r.em
        and any(c.isdecimal() for c in a.t)
        for r in rows
        for a, w in pairwise(ls[r.index])
    ):
        grid = digit_grid(rows, ls, rails)
        if grid:
            yield grid
            return
    # Seed from a repeated width. Include incomplete rows only when each
    # individual entry agrees with exactly one distinct aligned location.
    sizes = Counter(len(r.values) for r in rows if len(r.values) >= 2)
    if not sizes:
        return
    widths = sorted((n for n in sizes if sizes[n] >= 2), key=lambda n: (-sizes[n] * n, -n))
    for width in widths[:4]:
        dense = [r for r in rows if len(r.values) == width]
        em = median(r.em for r in dense)
        aligned = []
        for cells in zip(*(r.values for r in dense), strict=True):
            trials = []
            for name in ("r", "left", "x"):
                # Printed missing-value dots can be left-justified in
                # a column of right-justified amounts.
                digits = [getattr(c, name) for c in cells if c.amount is not None]
                xs = digits if len(digits) >= 2 else [getattr(c, name) for c in cells]
                mid = median(xs)
                # A stable left edge for a detached sign can mask the shared
                # digit edge on unsigned rows. Measure support on the full
                # column and bound the influence of an isolated outlier.
                cost = sum(min(abs(x - mid), em) for x in xs)
                trials.append((cost, name, mid))
            aligned.append(min(trials, key=lambda x: x[0])[1:])
        anchors = [median(r.values[j].x for r in dense) for j in range(width)]
        pitch = min(b - a for a, b in pairwise(anchors))
        if pitch < em * 1.2:
            continue
        limit = min(pitch * 0.36, em * 1.25)
        chosen = []
        for row in rows:
            if rails and any(
                w.t.translate(NEG) in ("(", ")", "-", "+", "$", "£", "¥", "€", "₹")
                for w in ls[row.index]
            ):
                bracketed = partition(row, ls[row.index], rails, anchors)
                if bracketed:
                    chosen.append(bracketed)
                    continue
            slots = [None] * width
            if (
                len(row.values) > width
                or row.label[0].x >= anchors[0] - em
                or row.label[-1].x >= anchors[0]
            ):
                continue
            for pos, v in enumerate(row.values):
                hits = [
                    j for j, (name, x) in enumerate(aligned) if abs(getattr(v, name) - x) <= limit
                ]
                if v.amount is None and not hits:
                    hits = [j for j, a in enumerate(anchors) if abs(v.x - a) < pitch * 0.45]
                if len(hits) != 1 or slots[hits[0]] is not None:
                    break
                if len(row.values) == width and hits[0] != pos:
                    break
                slots[hits[0]] = v
            else:
                chosen.append((row, slots))
        if sum(len(r.values) == width for r, _ in chosen) < 2:
            continue
        yield chosen, anchors, em
        break


def fragments(words, em):
    out = []
    for w in words:
        if not out or w.left - out[-1][-1].r > 0.85 * em:
            out.append([])
        out[-1].append(w)
    return out


def distribution(groups, xs, em):
    # A centered label can occupy the gap between two columns. Partition
    # contiguous children only if the adjacent title centers give a unique fit.
    mid = [(g[0].left + g[-1].r) / 2 for g in groups]
    sets = [[] for _ in groups]
    for j, x in enumerate(xs):
        costs = sorted((abs(v - x), i) for i, v in enumerate(mid))
        if len(costs) > 1 and costs[1][0] - costs[0][0] < 0.4 * em:
            return []
        sets[costs[0][1]].append(j)
    if any(
        not s or abs((xs[s[0]] + xs[s[-1]]) / 2 - m) > 1.35 * em
        for s, m in zip(sets, mid, strict=True)
    ):
        return []
    return sets


def headers(page, ls, start, xs, em, y, lower):
    n = len(xs)
    pitch = median(b - a for a, b in pairwise(xs))
    explicit = rulings.printed(page, ls, start, xs, em, y, lower)
    if explicit:
        return explicit
    cut = rulings.segmented_cut(page, xs, y, em) or xs[0] - pitch * 0.55
    rules = [
        (r["y"], r["x"], r["x"] + r["w"])
        for r in page["rules"]
        if r["w"] > em and y - 10 * em < r["y"] < y and r["h"] <= em * 0.4
    ]
    full = sorted(h for h, left, r in rules if left < cut and r > xs[-1])
    # The closest rule above the first body row can be the header's bottom.
    ceiling = max(lower, y - 8 * em)
    if len(full) > 1:
        top = [h for h in full if h < full[-1] - em * 0.7]
        if top:
            # A wrapped stub can push the first amount several lines
            # below the unit row. Respect the enclosing printed top edge.
            ceiling = max(lower, top[0])
    found = []
    for i in range(start - 1, max(-1, start - 14), -1):
        line = ls[i]
        cy = median(w.y for w in line)
        if cy < ceiling:
            break
        words = [w for w in line if cut <= w.x <= xs[-1] + 0.65 * pitch]
        if not words:
            continue
        if sum(bool(parse(w.t)) and not YEAR.fullmatch(w.t) for w in words) >= max(
            2, n // 2
        ) and any("," in w.t or "." in w.t for w in words):
            break
        if (
            line[0].x < cut
            and len(words) < n
            and (
                SCALE.search(text(line))
                or len(words) == 1
                and line[0].left < cut - em
                and len(line) > 4
            )
        ):
            continue
        if len(words) > n * 10:
            break
        groups = fragments(words, em)
        if (
            len(groups) == 1
            and n > 1
            and groups[0][0].x < xs[0]
            and groups[0][-1].x > xs[-1]
            and len(words) > n * 2
        ):
            break
        found.append((i, cy, groups))
    columns = [[] for _ in xs]
    evidence = [[] for _ in xs]
    used = []
    leaf = list(xs)
    for i, cy, groups in found:
        covered = set()
        partial = [
            (h, left, r)
            for h, left, r in rules
            if cy - 0.08 * em < h < cy + 1.45 * em and (left >= cut - em or r < xs[-1])
        ]
        assignments = []
        for g in groups:
            mid = (g[0].left + g[-1].r) / 2
            spans = [
                (abs(h - cy), [j for j, x in enumerate(xs) if left < x < r])
                for h, left, r in partial
                if left < mid < r and abs((left + r) / 2 - mid) < 1.5 * em
            ]
            target = min(spans)[1] if spans else []
            assignments.append(target)
        if len(groups) == n and not any(assignments):
            # Counts alone cannot disambiguate a broken two-word heading.
            mids = [(g[0].left + g[-1].r) / 2 for g in groups]
            if all(
                (j == 0 or x > (xs[j - 1] + xs[j]) / 2)
                and (j == n - 1 or x < (xs[j] + xs[j + 1]) / 2)
                and abs(x - xs[j]) < 0.65 * pitch
                for j, x in enumerate(mids)
            ):
                assignments = [[j] for j in range(n)]
        elif (
            not any(assignments)
            and all(columns)
            and len(groups) < n
            and (len(groups) > 1 or len(found) > 1)
        ):
            proposed = distribution(groups, leaf, em)
            if proposed and (len(groups) > 1 or len(set(map(tuple, columns))) < n):
                assignments = proposed
        for g, target in zip(groups, assignments, strict=True):
            if not target:
                mid = (g[0].left + g[-1].r) / 2
                j = min(range(n), key=lambda k: abs(xs[k] - mid))
                if abs(xs[j] - mid) > 0.47 * pitch:
                    continue
                target = [j]
            if covered.intersection(target):
                continue
            if len(target) == 1 and len(groups) == 1 and len(g) > 5:
                continue
            if len(target) == 1 and not columns[target[0]]:
                leaf[target[0]] = (g[0].left + g[-1].r) * 0.5
            for j in target:
                columns[j].insert(0, text(g))
                evidence[j].insert(0, ids(g))
            covered.update(target)
        if covered:
            used.append(i)
    return columns, evidence, min(used, default=start)


def context(ls, stop):
    head = []
    units = []
    for row in ls[max(0, stop - 8) : stop]:
        t = PAGE.sub("", text(row)).strip()
        if not t or len(t) > 190 or len(row) > 22 or sum(bool(parse(w.t)) for w in row) > 2:
            continue
        if SCALE.search(t):
            units.append(t)
        head.append((t, ids(row)))
    return " | ".join(t for t, _ in head), " | ".join(units), [i for _, ii in head for i in ii]


def wrapped(ls, row, em, left, positions, rules):
    if row.index == 0 or row.index - 1 in positions:
        return []
    prev = ls[row.index - 1]
    if (
        len(prev) < 2
        or prev[-1].r >= left
        or prev[-1].r < prev[0].left + 0.5 * (left - prev[0].left)
    ):
        return []
    y = median(w.y for w in prev)
    if not (0.65 * em < row.y - y < 1.55 * em):
        return []
    stub = prev[1:] if prev[0].t.rstrip(".").isdigit() else prev
    if stub is prev and (
        prev[-1].r < prev[0].left + 0.77 * (left - prev[0].left)
        or re.search(r"[.)][0-9]*$", prev[-1].t)
    ):
        return []
    if not stub or not (0.35 * em < row.label[0].left - stub[0].left < 2.5 * em):
        return []
    if any(r["w"] > em and r["x"] < prev[-1].r and y < r["y"] < row.y for r in rules):
        return []
    if any(parse(w.t) and w.em >= em * 0.8 for w in stub):
        return []
    return prev


def schedule(page, ls, cluster, lower):
    chosen, xs, em = cluster
    first = chosen[0][0]
    columns, anchors, head = headers(page, ls, first.index, xs, em, first.y, lower)
    title, unit, context_ids = context(ls, head)
    data = []
    held = []
    unusual_signs = []
    positions = {r.index for r, _ in chosen}
    body_left = min(slots[0].left for _, slots in chosen if slots[0])
    for row, slots in chosen:
        extra = wrapped(ls, row, em, body_left, positions, page["rules"])
        label = extra + row.label
        ordinal = []
        if (
            len(label) > 1
            and label[0].t.rstrip(".").isdigit()
            and label[1].left - label[0].r > 0.35 * em
        ):
            ordinal = ids(label[:1])
            label = label[1:]
        # A detached sign in an adjacent empty column can masquerade
        # as the next value's prefix. Withhold the amount in that case.
        if not row.bounded:
            # The center of a candidate amount moves when a sign is
            # attached. Check loose marks against the original digit
            # edges before trusting that center.
            suspect = set()
            for j, (a, b) in enumerate(pairwise(slots)):
                if not a or not b or a.amount is None or b.amount is None:
                    continue
                words = a.tokens + b.tokens
                for left, mark, right in zip(words, words[1:], words[2:], strict=False):
                    if mark.t.translate(NEG) not in ("-", "+") or not all(
                        any(c.isdecimal() for c in w.t) for w in (left, right)
                    ):
                        continue
                    if any(
                        left.x < r["x"] < right.x
                        and r["y"] < row.y < r["y"] + r["h"]
                        and r["h"] > r["w"]
                        for r in page["rules"]
                    ):
                        continue
                    dl, dr = mark.left - left.r, right.left - mark.r
                    own, other = (dl, dr) if mark in a.tokens else (dr, dl)
                    if other <= own * 2 or own > 2 * em:
                        suspect.update((j, j + 1))
            for j in sorted(suspect):
                held.append(ids(slots[j].tokens))
                slots[j] = None
            # Even if the width fallback builds a separate dash column,
            # prevent it from silently changing the neighboring amount.
            marks = [
                w
                for v in slots
                if v and v.amount is None
                for w in v.tokens
                if w.t.translate(NEG) in ("-", "+", "(", ")")
            ]
            for j, v in enumerate(slots):
                if not v or v.amount is None:
                    continue
                for mark in marks:
                    if min(abs(mark.left - v.r), abs(v.left - mark.r)) > 2 * em:
                        continue
                    if any(
                        min(mark.x, v.x) < r["x"] < max(mark.x, v.x)
                        and r["y"] < row.y < r["y"] + r["h"]
                        and r["h"] > r["w"]
                        for r in page["rules"]
                    ):
                        continue
                    held.append(ids(v.tokens) + [mark.i])
                    slots[j] = None
                    break
        for j, v in enumerate(slots):
            if v and v.amount is not None and v.tokens[-1].t.translate(NEG).endswith(("-", "+")):
                unusual_signs.append(ids(v.tokens))
            if not v or row.bounded or len(v.tokens) < 2:
                continue
            if (
                any(
                    min(mark.x, v.tokens[-1].x) < rail["x"] < max(mark.x, v.tokens[-1].x)
                    and rail["y"] <= row.y <= rail["y"] + rail["h"]
                    and rail["h"] > rail["w"]
                    for mark in v.tokens
                    for rail in page["rules"]
                )
                or (j and v.tokens[0].x <= (xs[j - 1] + xs[j]) / 2)
                or (j + 1 < len(xs) and v.tokens[-1].x >= (xs[j] + xs[j + 1]) / 2)
            ):
                held.append(ids(v.tokens))
                # The previous token may be the true owner of a suffix.
                # Suspend that amount too if the mark abuts it.
                if (
                    j
                    and slots[j - 1]
                    and v.tokens[0].t.translate(NEG) in ("-", "+")
                    and v.left - slots[j - 1].r < em
                ):
                    held.append(ids(slots[j - 1].tokens))
                    slots[j - 1] = None
                slots[j] = None
        data.append(
            dict(
                label=text(label),
                ordinal_word_ids=ordinal,
                prefix=text([w for w in extra + row.label if w.i in ordinal]),
                joined_stub=bool(extra),
                bounded=row.bounded,
                label_word_ids=ids(label),
                values=[v.amount if v else None for v in slots],
                formats=[v.style if v else None for v in slots],
                word_ids=[ids(v.tokens) if v else [] for v in slots],
            )
        )
    # Preserve possible missing operands and suspended punctuation for review.
    for i in range(first.index + 1, chosen[-1][0].index):
        if i not in positions and any(
            w.x >= body_left and parse(w.t) and parse(w.t)[0] is not None for w in ls[i]
        ):
            held.append(ids(ls[i]))
    return dict(
        held_word_ids=held,
        suffix_sign_ids=unusual_signs,
        page=page["number"],
        title=title,
        unit=unit,
        context_word_ids=context_ids,
        columns=columns,
        header_word_ids=anchors,
        rows=data,
        positions=xs,
        header_page=page["number"],
        review=["experimental"]
        + (
            ["ambiguous_sign"]
            if any(
                page["words"][i]["text"].strip().translate(NEG) in ("-", "+", "(", ")")
                for group in held
                for i in group
            )
            else []
        )
        + (["unassigned_operand"] if held else [])
        + (["trailing_sign"] if unusual_signs else []),
    )


def extract(page):
    if len(page["words"]) > MAX_WORDS or len(page["rules"]) > MAX_WORDS:
        return [], "page_limit"
    if len(page["words"]) * len(page["rules"]) > 16_000_000:
        return [], "geometry_limit"
    ls = lines(page)
    if len(ls) > MAX_ROWS:
        return [], "line_limit"
    candidates = [r for i, line in enumerate(ls) if (r := tail(line, i))]
    tables = []
    lower = -1
    rails = rulings.rail_index(page)
    for band in bands(candidates, ls):
        for cluster in clusters(band, ls, rails):
            tables.append(schedule(page, ls, cluster, lower))
        lower = band[-1].y + 0.5 * band[-1].em
    return tables, None
