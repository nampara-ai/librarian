"""Check detached sign membership using complete rows and physical boundaries."""

from bisect import bisect_left, bisect_right
from dataclasses import replace
from itertools import pairwise
from statistics import median

from evidence import bridge, p


def punctuation(w):
    return w.t.translate(p.NEG) in ("-", "+", "(", ")")


def group(page, ls):
    # Build a second line index without touching any text or input boxes.
    # A rule vetoes every cross-row link even if the other baseline is closer.
    bodies = []
    marks = []
    for n, row in enumerate(ls):
        numbers = [w for w in row if (a := p.parse(w.t)) and a[0] is not None]
        if len(numbers) >= 2 and any(c.isalpha() for c in p.text(row) if c):
            bodies.append((median(w.y for w in numbers), n, median(w.em for w in numbers), numbers))
        elif row and all(punctuation(w) for w in row):
            marks.extend((w, n) for w in row)
    if len(bodies) < 3 or not marks:
        return None
    bars = [(r["y"], r["x"], r["x"] + r["w"]) for r in page["rules"] if r["w"] > r["h"]]
    if (len(bars) + len(bodies)) * len(marks) > 2_000_000:
        return None
    moved = {}
    touched = set()
    failures = set()
    ys = [v[0] for v in bodies]
    for w, _n in marks:
        opts = []
        pos = bisect_left(ys, w.y)
        for y, i, em, digits in bodies[max(0, pos - 1) : pos + 1]:
            crossing = any(min(y, w.y) < q < max(y, w.y) and a < w.x < b for q, a, b in bars)
            if crossing:
                continue
            caps = [
                q for q, a, b in bars if a < min(w.x, digits[0].x) and b > max(w.x, digits[-1].x)
            ]
            enclosed = any(q < min(y, w.y) for q in caps) and any(q > max(y, w.y) for q in caps)
            if enclosed:
                low = max(q for q in caps if q < min(y, w.y))
                high = min(q for q in caps if q > max(y, w.y))
                isolated = bisect_left(ys, high) - bisect_right(ys, low) == 1
            else:
                isolated = False
            if not isolated and (
                abs(y - w.y) > 1.4 * em
                or w.x < digits[0].left - 5 * em
                or w.x > digits[-1].r + 5 * em
            ):
                continue
            if isolated and w.x < ls[i][0].left:
                continue
            opts.append((abs(y - w.y) / em, i, y))
        opts.sort()
        if not opts:
            continue
        if len(opts) > 1 and opts[1][0] - opts[0][0] < 0.25:
            failures.update(x[1] for x in opts)
            continue
        _, i, y = opts[0]
        moved[w.i] = (i, replace(w, y=y))
        touched.add(i)
    if not moved and not failures:
        return None
    result = [[w for w in row if w.i not in moved] for row in ls]
    for i, word in moved.values():
        result[i].append(word)
    for row in result:
        row.sort(key=lambda w: w.left)
    return result, touched, failures


def cells(page, lines, touched):
    """Demand one fully separated token sequence per printed field."""
    rails = bridge.rulings.rail_index(page)
    eligible = []
    for i, row in enumerate(lines):
        if not row or not any(c.isalpha() for c in p.text(row)):
            continue
        numbers = [w for w in row if (a := p.parse(w.t)) and a[0] is not None]
        if len(numbers) < 2 or (i < min(touched) and all(p.YEAR.fullmatch(w.t) for w in numbers)):
            continue
        em = median(w.em for w in numbers)
        y = median(w.y for w in numbers)
        cuts = bridge.rulings.cuts([x for x, a, b in rails if a < y < b], 0.1 * em)
        if not 4 <= len(cuts) <= p.MAX_COLS + 2:
            continue
        anchors = [(a + b) / 2 for a, b in pairwise(cuts[1:])]
        if len(anchors) < 2:
            continue
        template = p.Row(i, y, [], [], em)
        out = p.partition(template, row, rails, anchors)
        if not out:
            continue
        record, slots = out
        if any(
            e and e.amount is not None and not any(c.isdigit() for c in p.text(e.tokens))
            for e in slots
        ):
            continue
        eligible.append((record, slots, anchors))
    if len(eligible) < 3 or not touched <= {r.index for r, _, _ in eligible}:
        return None
    xs = eligible[0][2]
    if any(a != xs for _, _, a in eligible):
        return None
    if any(
        sum(1 for _, s, _ in eligible if s[j] and s[j].amount is not None) < 2
        for j in range(len(xs))
    ):
        return None
    chosen = [(r, s) for r, s, _ in eligible]
    # Compress only empty marker-only lines and retain the natural word IDs.
    dense = []
    mapping = {}
    for i, line in enumerate(lines):
        if line:
            mapping[i] = len(dense)
            dense.append(line)
    chosen = [(replace(r, index=mapping[r.index]), s) for r, s in chosen]
    t = p.schedule(page, dense, (chosen, xs, chosen[0][0].em), -1)
    if not all(t["columns"]) or len(set(map(tuple, t["columns"]))) != len(xs):
        return None
    return t


def audit(page, batch, stats):
    if len(batch) > 32 or len(page["words"]) > p.MAX_WORDS or len(page["rules"]) > 2048:
        return batch, False
    ls, which = bridge.geometry.row_index(page)
    grouped = group(page, ls)
    if not grouped:
        return batch, False
    lines, touched, failures = grouped
    lookup = {w.i: w for row in ls for w in row}
    if not failures and touched:
        fresh = cells(page, lines, touched) or unruled(page, lines, touched)
        if fresh:

            def amounts(t):
                return {
                    i: (v.lstrip("-"), style)
                    for r in t["rows"]
                    for ids, v, style in zip(r["word_ids"], r["values"], r["formats"], strict=True)
                    if v is not None
                    for i in ids
                    if any(c.isdecimal() for c in lookup[i].t)
                }

            prior = {i: v for old in batch for i, v in amounts(old).items()}
            current = amounts(fresh)
            if prior.items() <= current.items() and (
                all(old["header_page"] == page["number"] for old in batch)
                and len({t["unit"] for t in batch if t["unit"]}) <= 1
                and (len(batch) <= 1 or "aligned_stations" not in fresh["review"])
            ):
                if (
                    batch
                    and "aligned_stations" in fresh["review"]
                    and "ambiguous_sign" in batch[0]["review"]
                ):
                    # Preserve a prior explicit uncertainty until there is
                    # a physical boundary to resolve the previous hold.
                    for r in fresh["rows"]:
                        for j, ids in enumerate(r["word_ids"]):
                            if r["values"][j] is not None and any(
                                set(g) & set(ids) for g in batch[0]["held_word_ids"]
                            ):
                                fresh["held_word_ids"].append(ids)
                                r["values"][j] = r["formats"][j] = None
                                r["word_ids"][j] = []
                fresh["review"].append("physical_strip")
                fresh["grouped_mark_ids"] = sorted(
                    w.i for i in touched for w in lines[i] if which[w.i] != i
                )
                if batch:
                    old = batch[0]
                    if len(batch) > 1:
                        fresh["prior_sections"] = [
                            dict(
                                id=t["id"],
                                title=t["title"],
                                unit=t["unit"],
                                review=t["review"],
                                context_word_ids=t["context_word_ids"],
                            )
                            for t in batch
                        ]
                        for t in batch[1:]:
                            fresh["held_word_ids"].extend(t["held_word_ids"])
                            fresh["review"].extend(
                                v
                                for v in t["review"]
                                if v not in ("incomplete_heading", "repeated_heading")
                            )
                        fresh["review"].append("context_review")
                    for k in ("title", "unit", "context_word_ids"):
                        fresh[k] = old[k]
                    fresh["held_word_ids"].extend(old["held_word_ids"])
                    fresh["review"] = list(
                        dict.fromkeys(
                            fresh["review"]
                            + [
                                v
                                for v in old["review"]
                                if v not in ("incomplete_heading", "repeated_heading")
                            ]
                        )
                    )
                stats["reconstructed_strips"] += 1
                return [fresh], True
    if len(batch) > 1:
        # A separate physical run can fail to cover every section.
        # Hold unresolved nearby claims independently in each run.
        result = []
        changed = False
        for old in batch:
            candidate, modified = conservative(
                [old], lines, touched, failures, lookup, which, page, stats
            )
            result.extend(candidate)
            changed |= modified
        return result, changed
    return conservative(batch, lines, touched, failures, lookup, which, page, stats)


def conservative(batch, lines, touched, failures, lookup, which, page, stats):
    if not batch:
        return batch, False
    # Without reliable geometry, withhold unresolved signs on the
    # affected rows. A sign cannot be skipped by the fallback reader.
    from copy import deepcopy

    t = deepcopy(batch[0])
    used = bridge.owned(t)
    changed = False
    for r in t["rows"]:
        for j, (ii, v) in enumerate(zip(r["word_ids"], r["values"], strict=True)):
            if v is None:
                continue
            digit = next((lookup[i] for i in ii if any(c.isdecimal() for c in lookup[i].t)), None)
            if not digit:
                continue
            k = which[digit.i]
            if k not in touched | failures:
                continue
            unresolved = [
                w for w in lines[k] if punctuation(w) and which[w.i] != k and w.i not in used
            ]
            if not unresolved and k not in failures:
                continue
            t["held_word_ids"].append(ii + p.ids(unresolved))
            r["values"][j] = r["formats"][j] = None
            r["word_ids"][j] = []
            stats["held_strip"] += 1
            changed = True
    # A mark on a separate line can contaminate the last header tier.
    # Remove it only with placement evidence from the row pass. Leave
    # the operand itself in review whenever its owner remains unclear.
    if t["header_page"] == page["number"] and touched and t["header_word_ids"]:
        displaced = {w.i for n in touched for w in lines[n] if which[w.i] != n and punctuation(w)}
        original = t["header_word_ids"]
        paths = [[g for g in path if not set(g) <= displaced] for path in original]
        labels = [[p.text([lookup[i] for i in g]) for g in path] for path in paths]
        if paths != original and all(paths) and len(set(map(tuple, labels))) == len(labels):
            t["previous_header_word_ids"] = original
            t.update(header_word_ids=paths, columns=labels)
            changed = True
    if changed:
        t["review"] = list(dict.fromkeys(t["review"] + ["ambiguous_sign", "unassigned_operand"]))
    return ([t], True) if changed else (batch, False)


def unruled(page, lines, touched):
    """Require independent digit columns and complete header alignment.

    This path has no internal body dividers. A mark must have the same
    owner under both observed partitions. An uncertain mark vetoes the
    proposal. No interpolated edge is reported as an ink boundary.
    """
    if not touched:
        return None
    dense = []
    rows = []
    for i, line in enumerate(lines):
        if not line:
            continue
        digits = [w for w in line if (pair := p.parse(w.t)) and pair[0] is not None]
        if len(digits) >= 2 and any(c.isalpha() for w in line for c in w.t):
            rows.append((len(dense), i, digits))
        dense.append(line)
    if not rows or len(rows) > p.MAX_ROWS:
        return None
    # A cash schedule needs a header separator and bottom rule.
    top = min(touched)
    y = median(w.y for w in lines[top])
    caps = [
        r["y"]
        for r in page["rules"]
        if r["w"] > r["h"] and r["x"] < lines[top][0].x and r["x"] + r["w"] > lines[top][-1].x
    ]
    start = max((v for v in caps if v < y), default=None)
    end = min((v for v in caps if v > y), default=None)
    if start is None or end is None:
        return None
    body = [(i, j, g) for i, j, g in rows if start < g[0].y < end]
    if len(body) < 4 or not touched <= {j for i, j, g in body}:
        return None
    if any(b[0] != a[0] + 1 for a, b in pairwise(body)):
        return None
    width = max(len(g) for _, _, g in body)
    full = [g for _, _, g in body if len(g) == width]
    if len(full) < 3 or not 2 <= width <= p.MAX_COLS:
        return None
    xs = [median(w.x for w in col) for col in zip(*full, strict=True)]
    rails = bridge.rulings.rail_index(page)
    if any(xs[0] < q < xs[-1] and a < end and b > start for q, a, b in rails):
        return None
    em = median(w.em for g in full for w in g)
    pitch = min(b - a for a, b in pairwise(xs))
    if pitch < 4 * em:
        return None
    begin = body[0][0]
    columns, anchors, head = p.headers(page, dense, begin, xs, em, body[0][2][0].y, -1)
    if not all(columns) or len(set(map(tuple, columns))) != width:
        return None
    lookup = {w.i: w for row in dense for w in row}
    if any(not g or not g[-1] for g in anchors):
        return None
    hs = [median(lookup[i].x for i in g[-1]) for g in anchors]
    if any(abs(a - b) > 0.28 * pitch for a, b in zip(xs, hs, strict=True)):
        return None

    def thresholds(points):
        return [(a + b) / 2 for a, b in pairwise(points)]

    cuts = thresholds(xs)
    checks = thresholds(hs)
    result = []
    held = []
    for i, j, digits in body:
        line = dense[i]
        label = [w for w in line if w.x < min(hs[0], xs[0]) - 0.5 * pitch]
        if (
            not label
            or not any(c.isalpha() for c in p.text(label))
            or any(punctuation(w) for w in label)
        ):
            return None
        groups = [[] for _ in xs]
        for w in line[len(label) :]:
            field = bisect_right(cuts, w.x)
            if bisect_right(checks, w.x) != field or abs(xs[field] - w.x) > 0.62 * pitch:
                return None
            if any(w.left < x < w.r for x in cuts) and not punctuation(w):
                return None
            groups[field].append(w)
        values = []
        for q, group in enumerate(groups):
            if not group:
                values.append(None)
                continue
            nums = [w for w in group if w in digits]
            if len(nums) > 1 or (nums and abs(nums[0].x - xs[q]) > 0.19 * pitch):
                return None
            pair = p.parse("".join(w.t for w in group))
            if pair is None or (
                pair[0] is None
                and any(punctuation(w) and abs(w.x - hs[q]) > 0.2 * pitch for w in group)
            ):
                return None
            if any(
                w.t.translate(p.NEG) in ("+", "-", "(", ")")
                and len(group) > 1
                and abs(w.x - xs[q]) > 0.49 * pitch
                for w in group
            ):
                return None
            values.append(p.Entry(group, *pair))
        result.append(
            dict(
                physical_line=j,
                joined_stub=False,
                bounded=False,
                label=p.text(label),
                label_word_ids=p.ids(label),
                prefix="",
                ordinal_word_ids=[],
                values=[v.amount if v else None for v in values],
                formats=[v.style if v else None for v in values],
                word_ids=[p.ids(v.tokens) if v else [] for v in values],
            )
        )
    title, unit, context = p.context(dense, head)
    return dict(
        header_page=page["number"],
        page=page["number"],
        title=title,
        unit=unit,
        context_word_ids=context,
        columns=columns,
        header_word_ids=anchors,
        positions=xs,
        rows=result,
        review=["experimental", "inferred_edges", "aligned_stations"],
        held_word_ids=held,
        suffix_sign_ids=[],
    )
