"""Check omitted marks independently of the line and column extractors."""

from bisect import bisect_left, bisect_right
from itertools import pairwise

import physical as p


def guard(tables, ls, stats):
    # Search all physical baselines. A raised prefix can be absent even
    # from an apparently complete native row. Never guess its direction.
    words = {w.i: w for line in ls for w in line}
    symbols = set("()+-%" + p.CURRENCY)

    def marker(w):
        return all(c in symbols for c in w.t.translate(p.NEG))

    marks = sorted((w for w in words.values() if marker(w)), key=lambda w: w.y)
    ys = [w.y for w in marks]
    if not marks:
        return tables
    for t in tables:
        held = set()
        for r in t["rows"]:
            # Markers attached to other printed cells on this same line
            # already have an owner. A mark cited as a stub has none.
            assigned = {k for group in r["word_ids"] for k in group}
            for j, (v, ii) in enumerate(zip(r["values"], r["word_ids"], strict=True)):
                if v is None:
                    continue
                ticks = [words[k] for k in ii]
                digit = next(w for w in ticks if any(c.isdecimal() for c in w.t))
                em = digit.em
                # Require a compact sign-to-core join. Isolated accounting
                # currency prefixes may occupy the far side of a field.
                far = any(
                    b.left - a.r > 2 * em
                    and (
                        a.t.translate(p.NEG) in ("-", "+", "(")
                        or b.t.translate(p.NEG) in ("-", "+", ")")
                    )
                    for a, b in pairwise(ticks)
                )
                # A confirmed cell or two independent parent endpoints
                # constrain joins across right-aligned accounting whitespace.
                # Long joins under naked point anchors remain uncertain.
                if r.get("bounded") or t.get("reconstruction", {}).get("method") in (
                    "spans",
                    "endpoints",
                ):
                    far = False
                if ticks[0].t == "(" and ticks[-1].t == ")":
                    far = False
                around = marks[
                    bisect_left(ys, digit.y - 0.75 * em) : bisect_right(ys, digit.y + 0.75 * em)
                ]
                nearby = [
                    w.i
                    for w in around
                    if w.i not in assigned
                    and not (w.t in p.CURRENCY and r["formats"][j] in p.CURRENCY)
                    and max(w.left - digit.r, digit.left - w.r) <= 1.8 * em
                ]
                if not far and not nearby:
                    continue
                held.update(nearby)
                t["held_word_ids"].append(ii)
                r["values"][j] = None
                r["formats"][j] = None
                r["word_ids"][j] = []
                stats["mark_hold"] += 1
                t["review"] = list(
                    dict.fromkeys(t["review"] + ["unassigned_operand", "ambiguous_sign"])
                )
        if held:
            t["held_word_ids"].append(sorted(held))
    return tables
