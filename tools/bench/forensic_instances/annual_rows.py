"""Independent heading witnesses and complete currency rows on native schedules."""

import re
from collections import defaultdict
from copy import deepcopy
from itertools import pairwise
from statistics import median

import roll
from evidence import bridge, p

YEAR = re.compile(r"[12]\d{3}")
MARK = re.compile(r"[()+−-]")
CASH = frozenset("$€£¥")
DASH = frozenset("-\u2013\u2014\u2212")


def annual(table, lines, which, words):
    """Locate an entire ordered year run on one baseline. No scattered years."""
    groups = table["header_word_ids"]
    if not 2 <= len(groups) <= 8 or len(table["positions"]) != len(groups):
        return None
    if any(not g for g in groups):
        return None
    # Full date cells can repeat the same month and day before each year.
    if all(len(path) == 1 and len(path[0]) >= 2 for path in groups):
        dated = [[words[i] for i in path[0]] for path in groups]
        if (
            len({p.text(g[:-1]) for g in dated}) == 1
            and all(YEAR.fullmatch(g[-1].t) for g in dated)
            and len({which[w.i] for g in dated for w in g}) == 1
            and re.fullmatch(r"[A-Za-z]+[.]? [0-3]?\d,?", p.text(dated[0][:-1]))
        ):
            years = [g[-1].t for g in dated]
            xs = [g[-1].x for g in dated]
            pitch = min(b - a for a, b in pairwise(xs))
            steps = {int(b) - int(a) for a, b in pairwise(years)}
            if (
                steps in ({-1}, {1})
                and pitch > 0
                and all(abs(x - z) < pitch / 2 for x, z in zip(xs, table["positions"], strict=True))
            ):
                return years
    level = {}
    for j, path in enumerate(groups):
        for ids in path:
            if len(ids) == 1 and YEAR.fullmatch(words[ids[0]].t):
                level.setdefault(which[ids[0]], {})[j] = ids[0]
    candidates = []
    for i, run in level.items():
        if len(run) != len(groups):
            continue
        years = [words[run[j]] for j in range(len(groups))]
        values = [int(w.t) for w in years]
        if len({b - a for a, b in pairwise(values)}) != 1 or abs(values[1] - values[0]) != 1:
            continue
        if [w.i for w in lines[i] if YEAR.fullmatch(w.t)] != p.ids(years):
            continue
        pitch = min(b.x - a.x for a, b in pairwise(years))
        if pitch < 3 * median(w.em for w in years):
            continue
        if any(abs(w.x - x) > pitch / 2 for w, x in zip(years, table["positions"], strict=True)):
            continue
        candidates.append((i, years, pitch))
    if len(candidates) != 1:
        return None
    i, years, pitch = candidates[0]
    others = [
        (j, ids)
        for j, g in enumerate(groups)
        for ids in g
        if ids != [years[j].i] and any(YEAR.fullmatch(words[k].t) for k in ids)
    ]
    if others:
        if len(others) != 1 or others[0][0] != 0:
            return None
        suffix = others[0][1]
        n = which[suffix[0]]
        text = lines[n]
        if (
            n >= i
            or any(which[k] != n for k in suffix)
            or p.ids(text[-len(suffix) :]) != suffix
            or len(text) <= len(suffix)
            or text[0].left >= years[0].x - pitch
            or len(p.fragments(text, median(w.em for w in text))) != 1
            or not any(w.t.isalpha() for w in text[: -len(suffix)])
        ):
            return None
        table["prior_annual_path"] = deepcopy(groups)
        table["caption_word_ids"] = p.ids(text)
        k = groups[0].index(suffix)
        del groups[0][k]
        del table["columns"][0][k]
        table["review"].append("caption_separated")
    return [w.t for w in years]


def lanes(table, words):
    """Right edges are learned from complete printed rows, including negatives."""
    n = len(table["positions"])
    if not 2 <= n <= 8:
        return None
    samples = [[] for _ in range(n)]
    for row in table["rows"]:
        for j, (v, ids) in enumerate(zip(row["values"], row["word_ids"], strict=True)):
            if v is None:
                continue
            num = [words[i] for i in ids if any(s.isdigit() for s in words[i].t)]
            if len(num) == 1:
                samples[j].append(num[0])
    if min(map(len, samples)) < 2:
        return None
    edges = [median(w.r for w in s) for s in samples]
    em = median(w.em for s in samples for w in s)
    if min(b - a for a, b in pairwise(edges)) < 3 * em:
        return None
    if any(
        sum(abs(w.r - e) <= w.em for w in s) * 4 < len(s) * 3
        for s, e in zip(samples, edges, strict=True)
    ):
        return None
    return edges


def unpack(line, edges):
    """Require every lane and intact signed tokens. Detached marks veto recovery."""
    pos = len(line)
    cells = []
    for edge in reversed(edges):
        if pos < 2:
            return None
        target = line[pos - 1]
        if abs(target.r - edge) > target.em:
            return None
        if target.t not in DASH and not any(s.isdigit() for s in target.t):
            return None
        start = pos - 1
        if start and line[start - 1].t in CASH:
            start -= 1
        tokens = line[start:pos]
        raw = "".join(w.t for w in tokens)
        pair = (None, None) if target.t in DASH else p.parse(raw)
        if not pair or pair[1] == "percent":
            return None
        cells.append((p.ids(tokens), *pair))
        pos = start
    stub = line[:pos]
    if not stub or stub[-1].t in p.CURRENCY or MARK.fullmatch(stub[-1].t):
        return None
    if not any(c.isalpha() for w in stub for c in w.t):
        return None
    if stub[-1].r >= edges[0] - 0.5 * (edges[1] - edges[0]):
        return None
    if any(
        w.t in CASH or MARK.fullmatch(w.t) for w in stub if w.r > edges[0] - (edges[1] - edges[0])
    ):
        return None
    return stub, list(reversed(cells))


def close(a, b):
    if len(a) != len(b) or len(a) < 2:
        return False
    pitch = min(y - x for x, y in pairwise(a))
    return pitch > 0 and all(abs(x - y) < 0.16 * pitch for x, y in zip(a, b, strict=True))


def limits(t, which):
    idx = [which[i] for r in t["rows"] for g in r["word_ids"] for i in g]
    return (min(idx), max(idx)) if idx else None


def copy_header(t, source, method):
    t["header_page"] = source["header_page"]
    t["columns"] = deepcopy(source["columns"])
    t["header_word_ids"] = deepcopy(source["header_word_ids"])
    t["review"] = [
        v for v in t["review"] if v not in {"repeated_heading", "incomplete_heading"}
    ] + [method, "carried_header"]


def bind(t, idx, groups, explicit, tags, all_lines):
    """Withheld tables need independent evidence at both ends or local continuity."""
    pn = t["page"]
    if any(t["columns"]) or "incomplete_heading" not in t["review"]:
        return
    here = groups[pn]
    lines, which, _ = all_lines[pn]
    bounds = limits(t, which)
    if not bounds:
        return
    lo, hi = bounds
    if idx > 0:
        prev = here[idx - 1]
        anchor = limits(prev, which)
        if (
            not anchor
            or anchor[1] >= lo
            or prev["id"] not in explicit
            or not close(prev["positions"], t["positions"])
        ):
            return
        gap = lines[anchor[1] + 1 : lo]
        if not gap or any(any(c.isdigit() for w in line for c in w.t) for line in gap):
            return
        # A left section heading followed by an aligned currency row.
        if any(line[-1].r >= t["positions"][0] for line in gap):
            return
        if not any(w.t in CASH for w in lines[lo]):
            return
        if lines[lo][0].y - lines[anchor[1]][0].y > 10 * lines[lo][0].em:
            return
        copy_header(t, prev, "local_currency_continuation")
        tags["local_currency_continuation"] += 1
    elif len(here) == 1 and groups.get(pn - 1) and groups.get(pn + 1):
        prev, after = groups[pn - 1][-1], groups[pn + 1][0]
        if prev["id"] not in explicit or explicit.get(after["id"]) != explicit[prev["id"]]:
            return
        if not all(close(t["positions"], q["positions"]) for q in (prev, after)):
            return
        if lo or any(len(line) != 1 or not line[0].t.isdigit() for line in lines[hi + 1 :]):
            return
        if len(t["rows"]) != hi - lo + 1:
            return

        # Confirm matching period text (outside the year row) on both pages.
        def surrounding(s):
            grid, lines_by_id, _ = all_lines[s["page"]]
            row = max(
                lines_by_id[i]
                for g in s["header_word_ids"]
                for level in g
                for i in level
                if YEAR.fullmatch(grid_word(s, i).t)
            )
            return (
                p.text(grid[row - 1]).casefold() if row else "",
                [w.t for w in grid[row] if not YEAR.fullmatch(w.t)],
            )

        def grid_word(s, i):
            return all_lines[s["page"]][2][i]

        if surrounding(prev) != surrounding(after) or not all(surrounding(prev)):
            return
        copy_header(t, prev, "bracketed_years")
        t["next_heading"] = [after["header_page"], after["header_word_ids"]]
        tags["bracketed_years"] += 1


def recover(t, grid, edges, stats, occupied, page, *, fill_only=False):
    lines, which, words = grid
    bounds = limits(t, which)
    if not bounds:
        return
    lo, hi = bounds
    rows = t["rows"]
    assigned = defaultdict(set)
    for j, r in enumerate(rows):
        for g in r["word_ids"]:
            for i in g:
                assigned[which[i]].add(j)
    additions = []
    recovered = set()
    # Permit one trailing complete aligned currency row. A new printed
    # header or a gap stops this pass.
    for n in range(lo, min(hi + 2, len(lines))):
        line = lines[n]
        pair = unpack(line, edges)
        if not pair:
            continue
        stub, cells = pair
        ids = [i for g, _, _ in cells for i in g]
        if any(
            MARK.fullmatch(w.t) and w.left > stub[-1].r and abs(w.y - line[-1].y) < w.em
            for a in range(max(0, n - 1), min(len(lines), n + 2))
            if a != n
            for w in lines[a]
        ):
            continue
        currency = all(words[g[0]].t in CASH for g, _, _ in cells)
        if n > hi and (not currency or line[-1].y - lines[hi][-1].y > 2 * line[-1].em):
            continue
        if assigned.get(n):
            if len(assigned[n]) != 1:
                continue
            r = rows[next(iter(assigned[n]))]
            if not all(
                old == g or (not old and val is None and not occupied.intersection(g))
                for old, val, (g, _, _) in zip(r["word_ids"], r["values"], cells, strict=True)
            ):
                continue
            # Only independently witnessed, complete accounting currency rows
            # can fill holes in existing records.
            if currency and p.ids(stub) == r["label_word_ids"]:
                for j, (g, v, f) in enumerate(cells):
                    if not r["word_ids"][j] and g in t["held_word_ids"] and v is not None:
                        r["word_ids"][j] = g
                        r["values"][j] = v
                        r["formats"][j] = f
                        recovered.update(g)
                        stats["currency_hole"] += 1
            if fill_only:
                continue
            label = r["label_word_ids"]
            prefix = label[: -len(stub)]
            if (
                prefix
                and label[-len(stub) :] == p.ids(stub)
                and n
                and p.ids(lines[n - 1]) == prefix
                and (
                    words[prefix[-1]].t.endswith(":")
                    or (
                        currency
                        and n + 1 in assigned
                        and len({page["words"][i].get("font") for i in prefix}) == 1
                        and all(
                            page["words"][i].get("font") != page["words"][prefix[-1]].get("font")
                            for i in p.ids(stub)
                        )
                        and abs(lines[n + 1][0].left - stub[0].left) < stub[0].em / 2
                    )
                )
                and stub[0].left > words[prefix[0]].left
            ):
                r.update(section_word_ids=prefix, label_word_ids=p.ids(stub), label=p.text(stub))
                stats["section_split"] += 1
            elif label == p.ids(stub):
                # A hanging clause can end on a separate printed baseline.
                # Require lower-case continuity and the same type and indent.
                if (
                    n + 1 < hi
                    and n + 2 in assigned
                    and n + 1 not in assigned
                    and re.search(r"\b(?:and|or|of|for|to|in|the)$", p.text(stub), re.I)
                ):
                    tail = lines[n + 1]
                    if (
                        tail[0].t[:1].islower()
                        and not p.text(tail).endswith(":")
                        and tail[-1].r < edges[0] - (edges[1] - edges[0]) / 2
                        and not occupied.intersection(p.ids(tail))
                        and abs(tail[0].left - stub[0].left) < stub[0].em
                        and tail[0].y - stub[0].y < 2 * stub[0].em
                        and all(
                            page["words"][w.i].get("font") == page["words"][label[-1]].get("font")
                            for w in tail
                        )
                    ):
                        r.update(label_word_ids=label + p.ids(tail), label=p.text(stub + tail))
                        stats["trailing_stub"] += 1
                elif (
                    n >= 2
                    and n - 2 in assigned
                    and n - 1 not in assigned
                    and stub[0].t[:1].islower()
                ):
                    prior = lines[n - 1]
                    if (
                        not occupied.intersection(p.ids(prior))
                        and not p.text(prior).endswith((":", "."))
                        and prior[-1].r < edges[0] - (edges[1] - edges[0]) / 2
                        and prior[-1].r > stub[-1].r + stub[0].em
                        and abs(prior[0].left - stub[0].left) < stub[0].em
                        and stub[0].y - prior[0].y < 2 * stub[0].em
                        and all(
                            page["words"][w.i].get("font") == page["words"][label[0]].get("font")
                            for w in prior
                        )
                    ):
                        r.update(label_word_ids=p.ids(prior) + label, label=p.text(prior + stub))
                        stats["leading_stub"] += 1
            continue
        if fill_only:
            continue
        if occupied.intersection(ids + p.ids(stub)) or not any(v is not None for _, v, _ in cells):
            continue
        if n < hi:
            # Bracket an interior gap by two assigned lines. A section title
            # between them must stay in the stub and carry no amount.
            left = max((k for k in assigned if k < n), default=-1)
            right = min((k for k in assigned if k > n), default=len(lines))
            if left < 0 or right == len(lines) or right - left > 3:
                continue
            if any(
                lines[j][-1].r >= edges[0] - (edges[1] - edges[0]) / 2
                or any(c.isdigit() for c in p.text(lines[j]))
                for j in range(left + 1, right)
                if j != n
                and not (p.ids(lines[j]) in t["held_word_ids"] and unpack(lines[j], edges))
            ):
                continue
            if lines[right][-1].y - lines[left][-1].y > 8 * line[-1].em:
                continue
        if (
            p.parse(stub[-1].t)
            and any(c.isdigit() for c in stub[-1].t)
            and not re.search(r"\b(?:note|ref)\.?\s+[0-9]+$", p.text(stub), re.I)
        ):
            continue
        additions.append(
            dict(
                label_word_ids=p.ids(stub),
                label=p.text(stub),
                prefix="",
                ordinal_word_ids=[],
                word_ids=[g for g, _, _ in cells],
                values=[v for _, v, _ in cells],
                formats=[f for _, _, f in cells],
                bounded=False,
                joined_stub=False,
                source="recurring_edges",
            )
        )
        recovered.update(ids + p.ids(stub))
        stats["new_rows"] += 1
    if additions:
        rows.extend(additions)
        rows.sort(key=lambda r: min((which[i] for i in r["label_word_ids"]), default=0))
    if recovered:
        t["prior_held_words"] = t["held_word_ids"]
        t["held_word_ids"] = [
            [i for i in g if i not in recovered] for g in t["held_word_ids"] if set(g) - recovered
        ]
        t["review"].append("recurring_edges")
        occupied.update(recovered)


def appendix(t, grid, edges, stats, occupied, years):
    """A separately dated single-row appendix. Require the years, same
    geometry, a scale line, an explicit stub caption and currency at every lane."""
    lines, which, words = grid
    bounds = limits(t, which)
    if not bounds:
        return None
    _, last = bounds
    candidates = []
    for n in range(last + 1, len(lines)):
        line = lines[n]
        if [w.t for w in line] != years:
            continue
        matches = [
            [words[i] for g in path for i in g if words[i].t == yr]
            for yr, path in zip(years, t["header_word_ids"], strict=True)
        ]
        if not all(
            len(group) == 1 and abs(group[0].x - w.x) < w.em
            for group, w in zip(matches, line, strict=True)
        ):
            continue
        if n + 3 >= len(lines):
            continue
        scale, title, row = lines[n + 1 : n + 4]
        if (
            not p.SCALE.search(p.text(scale))
            or not title[-1].t.endswith(":")
            or title[-1].r >= edges[0]
        ):
            continue
        if any(c.isdigit() for c in p.text(scale) + p.text(title)):
            continue
        if row[-1].y - line[-1].y > 7 * line[-1].em:
            continue
        pair = unpack(row, edges)
        if not pair or not all(words[ids[0]].t in CASH and v is not None for ids, v, _ in pair[1]):
            continue
        if occupied.intersection(p.ids(row)):
            continue
        if any(unpack(other, edges) for other in lines[n + 4 :]):
            continue
        stub, cells = pair
        record = dict(
            label_word_ids=p.ids(stub),
            label=p.text(stub),
            prefix="",
            ordinal_word_ids=[],
            word_ids=[g for g, _, _ in cells],
            values=[v for _, v, _ in cells],
            formats=[f for _, _, f in cells],
            bounded=False,
            joined_stub=False,
        )
        candidates.append(
            dict(
                page=t["page"],
                header_page=t["page"],
                columns=[[w.t] for w in line],
                header_word_ids=[[[w.i]] for w in line],
                review=["experimental", "separate_dated_row"],
                positions=[words[g[-1]].x for g, _, _ in cells],
                rows=[record],
                title=p.text(title),
                unit=p.text(scale),
                context_word_ids=p.ids(scale + title),
                held_word_ids=[],
            )
        )
    if len(candidates) != 1:
        return None
    stats["separate_dated_row"] += 1
    return candidates[0]


def closure(groups, explicit, grids, pages, claimed, stats):
    """An undated continuation must have no conflicting headings, units
    or money marks. Carry the prior period only with exact additive support."""
    for pn, batch in groups.items():
        if not batch or not groups.get(pn - 1):
            continue
        before = groups[pn - 1][-1]
        t = batch[0]
        # Appendix candidates acquire an ID during final projection.
        # They cannot supply independently confirmed periods for another page.
        if before.get("id") not in explicit:
            continue
        e0 = lanes(before, grids[pn - 1][2])
        e1 = lanes(t, grids[pn][2])
        if not (e0 and e1 and close(e0, e1)):
            continue
        pair = [before, t]
        if "bracketed_years" in t["review"]:
            if not groups.get(pn + 1):
                continue
            pair.append(groups[pn + 1][0])
        elif t["id"] in explicit:
            if explicit[t["id"]] != explicit[before["id"]]:
                continue
        elif any(t["columns"]) or "incomplete_heading" not in t["review"]:
            continue
        if len({u["unit"].casefold() for u in pair if u.get("unit")}) > 1:
            continue
        if len({v for q in pair for r in q["rows"] for v in r["formats"] if v in CASH}) > 1:
            continue
        proof = roll.witness(pair, pages)
        if not proof:
            continue
        if not any(t["columns"]):
            lines, which, _ = grids[pn]
            extent = limits(t, which)
            if not extent:
                continue
            heading = [w for line in lines[: extent[0]] for w in line]
            if any(any(c.isdigit() for c in w.t) for w in heading):
                continue
            if any(w.left >= t["positions"][0] for w in heading):
                continue
            if (
                heading
                and not p.CONT.search(p.text(heading))
                and not p.SCALE.search(p.text(heading))
            ):
                continue
            copy_header(t, before, "balanced_continuation")
            stats["balanced_continuation"] += 1
            # Only fill empty currency slots after independently establishing
            # the inherited periods. The proof must survive byte for byte.
            recover(t, grids[pn], e1, stats, claimed[pn], pages[pn], fill_only=True)
            if roll.witness(pair, pages) != proof:
                raise ValueError("New amount affected period evidence")
        t["page_subtotal"] = proof
        stats["page_subtotal"] += 1


def adjust(doc, report, stats):
    if report["limits"]:
        return report
    orig = report["tables"] + report["withheld"]
    if not orig or not any(
        any(YEAR.fullmatch(s) for path in t["columns"] for s in path) for t in orig
    ):
        return report
    if any(len(page["words"]) > p.MAX_WORDS for page in doc["pages"]):
        return report
    pages = {q["number"]: q for q in doc["pages"]}
    grids = {}
    claimed = {}
    for page in doc["pages"]:
        lines, which = bridge.geometry.row_index(page)
        grids[page["number"]] = (lines, which, {w.i: w for line in lines for w in line})
        claimed[page["number"]] = set()
    groups = defaultdict(list)
    explicit = {}
    original = deepcopy(orig)
    for t in original:
        pn = t["page"]
        groups[pn].append(t)
        claimed[pn].update(
            i for r in t["rows"] for g in [r["label_word_ids"], *r["word_ids"]] for i in g
        )
        if t["header_page"] == pn and "repeated_heading" not in t["review"]:
            years = annual(t, *grids[pn])
            if years:
                explicit[t["id"]] = years
                if "caption_separated" in t["review"]:
                    stats["caption_separated"] += 1
    extras = []
    for pn, batch in groups.items():
        batch.sort(key=lambda s: int(s["id"].rsplit("s", 1)[1]))
        for idx, t in enumerate(batch):
            bind(t, idx, groups, explicit, stats, grids)
            if t["id"] not in explicit and "local_currency_continuation" not in t["review"]:
                continue
            grid = grids[pn]
            edges = lanes(t, grid[2])
            if edges and (
                any(grid[2][i].t in CASH for r in t["rows"] for g in r["word_ids"] for i in g)
                or (
                    p.SCALE.search(t.get("unit", ""))
                    and any(
                        sum(grid[2][i].t in CASH for i in group) == len(edges)
                        for group in t["held_word_ids"]
                    )
                )
            ):
                recover(t, grid, edges, stats, claimed[pn], pages[pn])
                if idx == len(batch) - 1 and t["id"] in explicit:
                    extra = appendix(t, grid, edges, stats, claimed[pn], explicit[t["id"]])
                    if extra:
                        extras.append(extra)
    for item in extras:
        groups[item["page"]].append(item)
    closure(groups, explicit, grids, pages, claimed, stats)
    if original == orig and not extras:
        return report
    out = bridge.reader.project(
        doc, complete_paths=True, extract=lambda page: (groups[page["number"]], None)
    )
    out.update({k: report[k] for k in ("source_blake3", "layout_blake3", "mode")})
    bridge.reader.verified(doc, out)

    def inventory(tables):
        return {
            (t["page"], tuple(g), v, f)
            for t in tables
            for r in t["rows"]
            for g, v, f in zip(r["word_ids"], r["values"], r["formats"], strict=True)
            if v is not None
        }

    if not inventory(report["tables"]) <= inventory(out["tables"]):
        raise ValueError("Lost signed source")
    return out
