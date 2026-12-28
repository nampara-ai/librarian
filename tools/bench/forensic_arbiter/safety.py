"""Veto incomplete or conflicting source ownership before changing a claim."""

from bisect import bisect_left, bisect_right
from statistics import median

from evidence import p


def marker_proof(rows, cols):
    """A bare hyphen needs repeated independent station and gutter support.

    A verified missing slot gets no numeric meaning. Any other detached
    mark remains unresolved. The independent amount edges exclude all
    marker observations.
    """
    known = set()
    for j in range(len(cols)):
        entries = [cells[j] for _, _, cells, _ in rows if cells[j]]
        marks = [c.tokens[0] for c in entries if c.tokens[0].t.translate(p.NEG) == "-"]
        if not marks:
            continue
        numbers = [c for c in entries if c.amount is not None]
        if len(marks) < 3 or len(numbers) < 3:
            continue
        right = median(v.r for v in numbers)
        if any(abs(w.r - right) > w.em for w in marks):
            continue
        for _, _, cells, _ in rows:
            c = cells[j]
            if c and c.tokens[0] in marks:
                mark = c.tokens[0]
                if all(
                    max(mark.left - x.r, x.left - mark.r) > 2 * mark.em
                    for x in cells
                    if x and x.amount is not None
                ):
                    known.add(mark.i)
    # Another bare mark beyond an independently identified empty field
    # cannot directly modify a number across that field. Require the
    # outer mark to share its own lane's recurring right edge as well.
    for j in range(len(cols)):
        nums = [cells[j] for _, _, cells, _ in rows if cells[j] and cells[j].amount is not None]
        if len(nums) < 3:
            continue
        right = median(c.r for c in nums)
        for _, _, cells, _ in rows:
            c = cells[j]
            if not c or c.tokens[0].t.translate(p.NEG) != "-":
                continue
            neighbors = [cells[i] for i in (j - 1, j + 1) if 0 <= i < len(cols)]
            if (
                all(x and x.tokens[0].i in known for x in neighbors)
                and abs(c.r - right) <= c.tokens[0].em
            ):
                known.add(c.tokens[0].i)
    return known


def check_rows(rows, xs, extents, lookup, dividers, proof):
    # Search all baselines in a vertical neighborhood and the complete
    # amount region. Native record boundaries cannot exclude a floating
    # sign from this inspection.
    symbols = set("+-()%" + p.CURRENCY)
    marks = sorted(
        (w for w in lookup.values() if all(c in symbols for c in w.t.translate(p.NEG))),
        key=lambda w: w.y,
    )
    ys = [w.y for w in marks]
    for _, label, cells, _ in rows:
        taken = {w.i for v in cells if v for w in v.tokens}
        numeric = [v for v in cells if v and v.amount is not None]
        for x, v in zip(xs, cells, strict=True):
            if not v:
                continue
            if v.tokens[0].t.translate(p.NEG) == "-" and v.tokens[0].i not in proof:
                return False
            if any(
                min(v.left, x) < q < max(v.r, x) and a < w.y < b
                for w in v.tokens
                for q, a, b in dividers
            ):
                return False
        if not numeric:
            continue
        for v in numeric:
            w = v.tokens[-1]
            left = max(
                [label[-1].r]
                + [q for q, a, b in dividers if q < w.x and a < w.y < b and q < extents[0][0]]
            )
            right = min(
                [q for q, a, b in dividers if q > extents[-1][1] and a < w.y < b]
                or [extents[-1][1] + 2 * w.em]
            )
            for s in marks[bisect_left(ys, w.y - 0.8 * w.em) : bisect_right(ys, w.y + 0.8 * w.em)]:
                if s.i not in taken and left < s.x < right:
                    return False
    return True


def prior_holds(old, new, lookup):
    """Keep old sign holds unless another geometric observation resolves them."""
    if "ambiguous_sign" not in old["review"]:
        return set()
    proof = set(new["election"]["marker_ids"])
    allowed = set()
    for r in new["rows"]:
        # All principal amounts must be printed under the same unit.
        units = [fmt for fmt in r["formats"] if fmt]
        if len(units) >= 2 and len(set(units)) == 1 and units[0] in p.CURRENCY:
            allowed.update(tuple(ii) for ii in r["word_ids"] if len(ii) == 2)
    held = set()
    for ii in old["held_word_ids"]:
        if tuple(ii) in allowed:
            continue
        # The prior ambiguous operand referred to a dash at another
        # verified station on that exact row.
        if proof.intersection(ii) and all(
            lookup[i].t.translate(p.NEG) not in ("(", ")", "-", "+") or i in proof for i in ii
        ):
            continue
        held.update(ii)
    return held
