"""Test a printed subtotal across a physical page break using exact decimal arithmetic."""

import re
from decimal import Decimal, localcontext

from evidence import bridge

TOTAL = re.compile(r"^(?:net\s+(?:cash|funds|proceeds)|(?:sub)?total\b)", re.I)


def amounts(row, page):
    values = []
    for value, g, style in zip(row["values"], row["word_ids"], row["formats"], strict=True):
        if value is None:
            raw = bridge.reader.bound(page, g).strip().lstrip("$").strip()
            if raw not in ("-", "\u2013", "\u2014", "\u2212"):
                return None
            values.append(None)
        elif style in ("percent", None):
            return None
        else:
            values.append(Decimal(value))
    return values


def witness(tables, pages):
    """Search contiguous suffixes and full intervening pages. Reject nonunique proofs.

    Require distinct nonzero balances, printed operands on both sides in each
    period and a single ordering across the full width. A dash contributes no
    operand. A blank disqualifies the equation. Never round a balance to fit.
    """
    if len(tables) < 2 or not all(t["rows"] for t in tables):
        return None
    width = len(tables[0]["columns"])
    if width < 2 or any(len(t["columns"]) != width for t in tables):
        return None
    found = []
    with localcontext() as ctx:
        ctx.prec = 160
        # Only the first closing subtotal on the last page is eligible.
        prefix = [(t, r) for t in tables[1:-1] for r in range(len(t["rows"]))]
        last = tables[-1]
        stop = next(
            (j for j, r in enumerate(last["rows"]) if TOTAL.match(r["label"].strip())), None
        )
        if stop is None:
            return None
        target = amounts(last["rows"][stop], pages[last["page"]])
        if not target or not all(target) or len(set(target)) != width:
            return None
        prefix.extend((last, j) for j in range(stop))
        if not prefix:
            return None
        right = [Decimal(0)] * width
        for t, j in prefix:
            vector = amounts(t["rows"][j], pages[t["page"]])
            if not vector:
                return None
            right = [a + (b or 0) for a, b in zip(right, vector, strict=True)]
        if not all(right) or len(set(right)) != width:
            return None
        first = tables[0]
        left = [Decimal(0)] * width
        for j in reversed(range(len(first["rows"]))):
            row = first["rows"][j]
            if TOTAL.match(row["label"].strip()):
                break
            vector = amounts(row, pages[first["page"]])
            if not vector:
                break
            left = [a + (b or 0) for a, b in zip(left, vector, strict=True)]
            if not all(left) or len(set(left)) != width:
                continue
            if all(a + b == c for a, b, c in zip(left, right, target, strict=True)):
                found.append(
                    dict(
                        operands=[[first["id"], r] for r in range(j, len(first["rows"]))]
                        + [[t["id"], i] for t, i in prefix],
                        target=[last["id"], stop],
                        columns=width,
                    )
                )
    return found[0] if len(found) == 1 else None
