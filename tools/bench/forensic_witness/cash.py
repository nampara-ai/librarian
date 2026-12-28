"""Prove a cash flow continuation from two independently printed page totals.

Use printed money only. A blank detail lane cannot enter the subtotal test.
"""

import re
from copy import deepcopy
from decimal import Decimal, localcontext
from itertools import pairwise, permutations

import binding
import custody

ledger = custody.ledger
p = custody.physical
annual = ledger.annual_rows
DOTS = re.compile(r"[.·]{6,}")
ACT = re.compile(r"^net\s+(?:cash|change)\b.*?\b(operating|investing|financing)\s+activit", re.I)
MOVE = re.compile(r"\b(?:increase|decrease|change)\b", re.I)
RATE = re.compile(r"\b(?:exchange rate|currency (?:translation|fluctuation))", re.I)
DASH = annual.DASH


def parts(line, edges):
    # Assign only a trailing run of printed amounts to established right edges.
    # Currency glyphs may sit well left of the digits.
    k = len(line)
    cells = []
    for edge in reversed(edges):
        if not k or abs(line[k - 1].r - edge) > 1.3 * line[k - 1].em:
            cells.append(([], None, None))
            continue
        end = k
        k -= 1
        if (
            line[k].t == ")"
            and k
            and line[k - 1].t.startswith("(")
            and line[k].left - line[k - 1].r < line[k].em
        ):
            k -= 1
        if k and line[k - 1].t in annual.CASH:
            k -= 1
        tokens = line[k:end]
        val = (None, None) if tokens[-1].t in DASH else p.parse("".join(w.t for w in tokens))
        if not val or val[1] == "percent" or (val[0] is None and tokens[-1].t not in DASH):
            return None
        cells.append((p.ids(tokens), *val))
    if not any(v is not None for _, v, _ in cells):
        return None
    if k and (
        line[k - 1].r > edges[0] - (edges[1] - edges[0]) / 2 or annual.MARK.fullmatch(line[k - 1].t)
    ):
        return None
    return line[:k], list(reversed(cells))


def records(paper, edges, start):
    records = []
    pitch = min(b - a for a, b in pairwise(edges))
    for n, line in enumerate(paper.lines):
        if n <= start:
            continue
        split = parts(line, edges)
        if not split:
            continue
        stub, cells = split
        previous = paper.lines[n - 1] if n else []
        if previous and previous[-1].r < edges[0] - pitch / 2 and not previous[-1].t.endswith(":"):
            delta = line[0].y - previous[0].y
            # A single dangling word can itself be a soft wrap.
            if len(previous) == 1 and n >= 2 and previous[0].t[:1].islower():
                above = paper.lines[n - 2]
                if (
                    edges[0] - 1.5 * pitch <= above[-1].r < edges[0] - pitch / 2
                    and abs(above[0].left - previous[0].left) < previous[0].em
                    and previous[0].y - above[0].y < 1.5 * previous[0].em
                    and not above[-1].t.endswith(":")
                ):
                    previous = above + previous
            em = max(line[0].em, previous[0].em)
            # A short baseline displacement, a separate line of leaders, or a
            # full-width wrapping label with a hanging indent.
            if (not stub and 0 < delta <= 1.5 * em) or (
                stub
                and abs(previous[0].left - stub[0].left) <= 1.5 * em
                and 0 < delta <= 2 * em
                and (
                    (len(stub) == 1 and DOTS.fullmatch(stub[0].t))
                    or (
                        max(w.r for w in previous) >= edges[0] - 1.5 * pitch
                        and paper.words[previous[0].i]["font"] == paper.words[stub[0].i]["font"]
                        and not previous[-1].t.endswith(".")
                        and not p.parse(previous[-1].t)
                    )
                )
            ):
                stub = previous + stub
        if not any(c.isalpha() for w in stub for c in w.t):
            continue
        records.append(
            dict(
                label_word_ids=p.ids(stub),
                label=p.text(stub),
                prefix="",
                ordinal_word_ids=[],
                word_ids=[g for g, _, _ in cells],
                values=[v for _, v, _ in cells],
                formats=[f for _, _, f in cells],
                physical_line=n,
                bounded=False,
                joined_stub=stub[0].y != line[0].y,
            )
        )
    return records


def values(row):
    if any(v is None for v in row["values"]):
        return None
    return tuple(map(Decimal, row["values"]))


def total(rows, target, page, *, minimum=2):
    # A physical dash is an omission marker. Never append a numeric zero.
    ok = []
    for j, value in enumerate(target["values"]):
        terms = []
        for row in rows:
            v = row["values"][j]
            if v is not None:
                terms.append(Decimal(v))
            else:
                raw = ledger.reader.bound(page[row["page"]], row["word_ids"][j]).lstrip("$").strip()
                if raw not in DASH:
                    break
        else:
            if len(terms) < minimum or value is None or sum(terms) != Decimal(value):
                return None
            ok.append(j)
    return ok


def printed_number(page):
    # Accept one isolated printed footer. Ignore embedded years and data rows.
    if not page["words"]:
        return None
    last = p.lines(page)[-1]
    if len(last) != 1:
        return None
    mark = re.fullmatch(r"(?i)([a-z]{0,3}[-.]?)?(\d{1,4})", last[0].t)
    if not mark:
        return None
    return ((mark[1] or "").lower(), int(mark[2]))


def consecutive(a, b):
    if a["number"] + 1 != b["number"]:
        return False
    prev, after = printed_number(a), printed_number(b)
    return prev is None or after is None or (prev[0] == after[0] and prev[1] + 1 == after[1])


def movement_break(left, right, years, where):
    """The three printed totals precede the page break, and movement starts the next page."""
    if len(right) < 3 or len(years) < 2 or len(years) > 5:
        return None
    change, start, end = right[:3]
    if not MOVE.search(change["label"]) or not all("cash" in r["label"].lower() for r in right[:3]):
        return None
    if "beginning" not in start["label"].lower() or "end" not in end["label"].lower():
        return None
    if start["label"].lower().replace("beginning", "end") != end["label"].lower():
        return None
    a, b, c = (values(left[where[k][1]]) for k in ("operating", "investing", "financing"))
    d, o, z = map(values, (change, start, end))
    if not (a and b and c and d and o and z):
        return None
    width = len(years)
    if any(o[i] + d[i] != z[i] for i in range(width)):
        return None
    chronological = sorted(range(width), key=lambda i: int(years[i]))
    choices = [
        perm
        for perm in permutations(range(width))
        if all(a[i] + b[i] + c[i] == d[j] for i, j in enumerate(perm))
        and all(
            int(years[x]) + 1 == int(years[y]) and z[perm[x]] == o[perm[y]]
            for x, y in pairwise(chronological)
        )
    ]
    if choices != [tuple(range(width))]:
        return None
    return dict(
        movement_break=True,
        opening=1,
        closing=2,
        order=list(choices[0]),
        financing_columns=[],
        permutations_checked=len(list(permutations(range(width)))),
    )


def closing(left, right, years, where):
    """A break between opening and closing balances supplies a direct carry."""
    if len(left) < 5 or not right or not 2 <= len(years) <= 5:
        return None
    if not all(x[0] == 0 for x in where.values()) or where["financing"][1] != len(left) - 3:
        return None
    start, end = left[-1], right[0]
    if not MOVE.search(left[-2]["label"]) or "cash" not in left[-2]["label"].lower():
        return None

    def cash_scope(row, part):
        title = row["label"].lower()
        if "cash" not in title or not re.search(rf"\b{part}\b", title):
            return None
        return re.sub(rf"\b{part}\b", "", title).split()

    if not cash_scope(start, "beginning") or cash_scope(start, "beginning") != cash_scope(
        end, "end"
    ):
        return None
    operands = [values(left[where[k][1]]) for k in ("operating", "investing", "financing")]
    change, op, close = map(values, (left[-2], start, end))
    if not all(operands) or not change or not op or not close:
        return None
    width = len(years)
    if not all(sum(col[j] for col in operands) == change[j] for j in range(width)):
        return None
    order = sorted(range(width), key=lambda j: int(years[j]))
    choices = []
    for perm in permutations(range(width)):
        if all(op[j] + change[j] == close[perm[j]] for j in range(width)) and all(
            int(years[b]) == int(years[a]) + 1 and close[perm[a]] == op[b]
            for a, b in pairwise(order)
        ):
            choices.append(perm)
    if choices != [tuple(range(width))]:
        return None
    return dict(
        closing_break=True,
        opening=len(left) - 1,
        closing=0,
        order=list(choices[0]),
        financing_columns=[],
        permutations_checked=len(list(permutations(range(width)))),
    )


def witness(left, right, years, pages):
    """Match each continuation lane to one opening lane using independent totals."""
    with localcontext() as ctx:
        ctx.prec = 160
        blocks = [left, right]
        where = {}
        for side, rows in enumerate(blocks):
            for i, row in enumerate(rows):
                match = ACT.search(row["label"])
                if match:
                    kind = match[1].lower()
                    if kind in where:
                        return None
                    where[kind] = (side, i)
        if set(where) != {"operating", "investing", "financing"}:
            return None
        op, inv, fin = (where[k] for k in ("operating", "investing", "financing"))
        if op < inv < fin and fin[0] == 0:
            if fin[1] == len(left) - 1:
                return movement_break(left, right, years, where)
            return closing(left, right, years, where)
        if not (op < inv < fin and op[0] == 0 and fin[0] == 1):
            return None
        a, b, c = values(left[op[1]]), values(blocks[inv[0]][inv[1]]), values(right[fin[1]])
        if not (a and b and c):
            return None
        # A unique increase/decrease, optional exchange row and a printed
        # beginning/end pair in sequence. No free sign fitting or subset search.
        pos = fin[1] + 1
        begin = next(
            (
                k
                for k in range(pos, min(len(right), pos + 4))
                if re.search(r"\b(?:beginning|january 1|start of)\b", right[k]["label"], re.I)
            ),
            None,
        )
        if begin is None or begin + 1 >= len(right):
            return None
        end = begin + 1
        if not re.search(r"\b(?:end|december 31|close)\b", right[end]["label"], re.I):
            return None
        if any("cash" not in right[idx]["label"].lower() for idx in (begin, end)):
            # Some schedules print the common account immediately above the pair.
            pg = pages[right[begin]["page"]]
            lines, which = ledger.bridge.geometry.row_index(pg)
            ib = which[right[begin]["label_word_ids"][0]]
            ie = which[right[end]["label_word_ids"][0]]
            if (
                ib == 0
                or ie != ib + 1
                or not re.fullmatch(
                    r"cash(?:,? and cash equivalents)?:", p.text(lines[ib - 1]), re.I
                )
            ):
                return None
        moves = [
            i
            for i in range(pos, begin)
            if "cash" in right[i]["label"].lower()
            and MOVE.search(right[i]["label"])
            and not RATE.search(right[i]["label"])
        ]
        if not moves:
            return None
        movement = moves[0]
        d, o, z = (values(right[k]) for k in (movement, begin, end))
        if not (d and o and z):
            return None
        delta = d
        bridge = []
        if len(moves) > 1:
            # Discontinued operations can sit between total movement and the
            # continuing-operations movement used by the balance reconciliation.
            if (
                len(moves) != 3
                or moves != list(range(pos, begin))
                or "discontinued" not in right[moves[1]]["label"].lower()
                or "continuing" not in right[moves[2]]["label"].lower()
            ):
                return None
            bridge = moves[1:]
            delta = values(right[moves[2]])
            if not delta or total(
                [right[moves[0]], right[moves[1]]], right[moves[2]], pages, minimum=1
            ) != list(range(len(a))):
                return None
        # Classify effects by their printed location. A blank is never a term.
        extras = [i for i in range(pos, begin) if i not in moves]
        rate_before = [Decimal(0)] * len(a)
        rate_after = [Decimal(0)] * len(a)
        for idx in extras:
            row = right[idx]
            if not (
                RATE.search(row["label"]) or re.search(r"cash.*held for sale", row["label"], re.I)
            ):
                return None
            parsed = ledger.roll.amounts(row, pages[row["page"]])
            if parsed is None:
                return None
            changes = rate_before if idx < movement else rate_after
            for col, v in enumerate(parsed):
                if v is not None:
                    changes[col] += v
        width = len(a)
        if len(years) != width or not 2 <= width <= 5:
            return None
        if not all(o[j] + delta[j] + rate_after[j] == z[j] for j in range(width)):
            return None
        fits = []
        # Match by activity and carry without relying on proposed x order.
        for order in permutations(range(width)):
            if not all(a[i] + b[i] + c[j] + rate_before[j] == d[j] for i, j in enumerate(order)):
                continue
            chronology = sorted(range(width), key=lambda i: int(years[i]))
            if all(
                int(years[y]) == int(years[x]) + 1 and z[order[x]] == o[order[y]]
                for x, y in pairwise(chronology)
            ):
                fits.append(order)
        if fits != [tuple(range(width))]:
            return None
        investing = None
        if inv[0]:
            # The break may precede the investing subtotal. Prove it using
            # preceding investing detail on both pages before using it.
            investing = total(left[op[1] + 1 :] + right[: inv[1]], right[inv[1]], pages)
            if not investing:
                return None
            operands = right[inv[1] + 1 : fin[1]]
        else:
            operands = left[inv[1] + 1 :] + right[: fin[1]]
        confirmed = total(operands, right[fin[1]], pages)
        if not confirmed:
            return None
        return dict(
            activities=[op[1], inv[1], fin[1]],
            movement=movement,
            effects=extras,
            reconciliation=bridge,
            opening=begin,
            closing=end,
            investing_columns=investing,
            investing_page=inv[0],
            financing_columns=confirmed,
            order=list(fits[0]),
            permutations_checked=len(list(permutations(range(width)))),
        )


def stamp(rows, pn):
    return [dict(r, page=pn) for r in rows]


def restore_heading(table, paper, grid):
    # Require a single native row of years spanning every printed lane.
    if any(table["columns"]):
        return None
    choices = []
    width = len(table["positions"])
    first = min(paper.which[i] for r in table["rows"] for g in r["word_ids"] for i in g)
    for line in paper.lines[:first]:
        if len(line) != width or not all(annual.YEAR.fullmatch(w.t) for w in line):
            continue
        t = deepcopy(table)
        t["columns"] = [[w.t] for w in line]
        t["header_word_ids"] = [[[w.i]] for w in line]
        t["header_page"] = t["page"]
        if not annual.annual(t, *grid) or not paper.year_row(t):
            continue
        t["title"], t["unit"], t["context_word_ids"] = p.context(
            paper.lines, paper.which[line[0].i]
        )
        t["review"] = [
            q for q in t["review"] if q not in ("incomplete_heading", "repeated_heading")
        ] + ["verified_year_line"]
        choices.append(t)
    return choices[0] if len(choices) == 1 else None


def stitch(doc, rep, stats):
    """Try one unambiguous adjacent cash-flow pair. Decline on loss of prior evidence."""
    if rep["limits"] or len(doc["pages"]) != 2 or not rep["withheld"]:
        return rep
    first, second = doc["pages"]
    if not consecutive(first, second) or any(any(t["columns"]) for t in rep["withheld"]):
        return rep
    t1 = [t for t in rep["tables"] if t["page"] == first["number"]]
    t2 = [t for t in rep["tables"] if t["page"] == second["number"]]
    if len(t1) > 1 or any("balanced_continuation" not in t["review"] for t in t2):
        return rep
    if any(
        len(q["words"]) > p.MAX_WORDS or any(w.get("origin") != "native" for w in q["words"])
        for q in doc["pages"]
    ):
        return rep
    left, right = custody.Paper(first), custody.Paper(second)
    grid = (left.lines, left.which, {w.i: w for line in left.lines for w in line})
    if t1:
        src = t1[0]
    else:
        missing = [t for t in rep["withheld"] if t["page"] == first["number"]]
        if len(missing) != 1:
            return rep
        src = restore_heading(missing[0], left, grid)
    if not src or src["page"] != src["header_page"]:
        return rep
    years = annual.annual(deepcopy(src), *grid)
    edges = annual.lanes(src, grid[2])
    if not years or not edges or not left.year_row(src) or not left.context(src):
        return rep
    start = max(left.which[i] for g in src["header_word_ids"] for group in g for i in group)
    if not re.search(
        r"cash\s+flows?", p.text([w for line in left.lines[: start + 2] for w in line]), re.I
    ):
        return rep
    units = {u for row in src["rows"] for u in row["formats"] if u in annual.CASH}
    units.update(
        w.t
        for line in right.lines
        for w in line
        if w.t in annual.CASH and w.r >= edges[0] - (edges[1] - edges[0])
    )
    if len(units) > 1:
        return rep
    lrows, rrows = records(left, edges, start), records(right, edges, -1)
    pages = {q["number"]: q for q in (first, second)}
    proof = witness(stamp(lrows, src["page"]), stamp(rrows, second["number"]), years, pages)
    if not proof:
        return rep

    # Require exact retention of the original amount groups and columns inside
    # an accepted table, even when merging a partial second projection.
    def facts(rows):
        return {
            (j, tuple(ids), v, style)
            for r in rows
            for j, (ids, v, style) in enumerate(
                zip(r["word_ids"], r["values"], r["formats"], strict=True)
            )
            if v is not None
        }

    if any(not facts(prior["rows"]) <= facts(rrows) for prior in t2):
        return rep
    first_new = deepcopy(src)

    # Keep existing row identity and printed token membership on all known claims.
    def anchor(row):
        return tuple(i for g in row["word_ids"] for i in g)

    orig = {anchor(r): r for r in src["rows"]} if t1 else {}
    for prior in t2:
        if prior["columns"] != src["columns"] or prior["header_word_ids"] != src["header_word_ids"]:
            return rep
        old_rows = {anchor(row): row for row in prior["rows"]}
        matches = {anchor(r): r for r in rrows}
        for ids, row in old_rows.items():
            candidate = matches.get(ids)
            if candidate is None or not set(row["label_word_ids"]).issubset(
                candidate["label_word_ids"]
            ):
                return rep

    if (t1 and len(orig) != len(src["rows"])) or not orig.keys() <= {anchor(r) for r in lrows}:
        return rep
    first_new["rows"] = [deepcopy(orig.get(anchor(r), r)) for r in lrows]
    proof2 = witness(
        stamp(first_new["rows"], src["page"]), stamp(rrows, second["number"]), years, pages
    )
    if proof2 != proof:
        return rep
    link, reasons = binding.binding(left, right, first_new["rows"], rrows, years, proof, edges)
    if reasons:
        stats.update(reasons)
        return rep
    end = dict(
        page=second["number"],
        header_page=src["page"],
        columns=deepcopy(src["columns"]),
        header_word_ids=deepcopy(src["header_word_ids"]),
        review=["experimental", "carried_header", "cash_reconciliation"],
        rows=rrows,
        positions=src["positions"][:],
        caption_link=link,
        **binding.context(right, link),
        held_word_ids=[],
        cash_proof=proof,
    )
    if not annual.lanes(end, {w.i: w for line in right.lines for w in line}):
        return rep
    output = ledger.reader.project(
        doc, complete_paths=True, extract=lambda pg: ([first_new if pg is first else end], None)
    )
    output.update({k: rep[k] for k in ("mode", "source_blake3", "layout_blake3")})
    ledger.reader.verified(doc, output)
    if output["withheld"]:
        return rep
    stats.update(
        pairs=1,
        financing_lanes=len(proof["financing_columns"]),
        unproved_lanes=0
        if proof.get("closing_break") or proof.get("movement_break")
        else len(years) - len(proof["financing_columns"]),
        closing_breaks=int(proof.get("closing_break", False)),
        movement_breaks=int(proof.get("movement_break", False)),
    )
    return output


def lower_leaders(doc, rep, stats):
    """Require repeated two-line rows, a fixed leader end and an exact multi-year footing."""
    if len(doc["pages"]) != 1 or len(rep["tables"]) != 1 or rep["withheld"] or rep["limits"]:
        return rep
    t = rep["tables"][0]
    page = doc["pages"][0]
    if len(page["words"]) > p.MAX_WORDS or t["header_page"] != page["number"]:
        return rep
    paper = custody.Paper(page)
    grid = (paper.lines, paper.which, {w.i: w for line in paper.lines for w in line})
    words = grid[2]
    if sum(bool(DOTS.fullmatch(line[0].t)) for line in paper.lines) < 3:
        return rep
    years = annual.annual(deepcopy(t), *grid)
    edges = annual.lanes(t, words)
    if not years or not edges or not paper.year_row(t):
        return rep
    start = max(paper.which[i] for g in t["header_word_ids"] for level in g for i in level)
    rows = records(paper, edges, start)
    if len(rows) <= len(t["rows"]) or not ACT.search(rows[-1]["label"]):
        return rep
    known = {tuple(r["label_word_ids"]): r["word_ids"] for r in t["rows"]}
    proposed = {tuple(r["label_word_ids"]): r["word_ids"] for r in rows}
    if any(proposed.get(a) != b for a, b in known.items()):
        return rep
    marks = []
    for r in rows[:-1]:
        label = r["label_word_ids"]
        mark = words[label[-1]]
        if (
            len(label) < 2
            or not DOTS.fullmatch(mark.t)
            or paper.which[label[-2]] + 1 != paper.which[mark.i]
            or abs(mark.left - words[label[0]].left) > mark.em
            or not all(r["word_ids"])
            or any(
                paper.fault(label, g, [])
                for g, v in zip(r["word_ids"], r["values"], strict=True)
                if v is not None
            )
        ):
            return rep
        marks.append(mark)
    if max(w.r for w in marks) - min(w.r for w in marks) > min(w.em for w in marks):
        return rep
    with localcontext() as ctx:
        ctx.prec = 160
        confirmed = total(stamp(rows[:-1], page["number"]), rows[-1], {page["number"]: page})
        if not confirmed or len(confirmed) != len(years):
            return rep
    candidate = deepcopy(t)
    candidate["rows"] = rows
    candidate["review"].append("separate_leaders")
    candidate["leader_footing"] = [w.i for w in marks]
    out = ledger.reader.project(doc, complete_paths=True, extract=lambda _: ([candidate], None))
    out.update({k: rep[k] for k in ("mode", "source_blake3", "layout_blake3")})
    ledger.reader.verified(doc, out)
    if out["withheld"]:
        return rep
    stats.update(lower_leaders=1, added_rows=len(rows) - len(t["rows"]))
    return out


def propose(doc, rep, stats):
    from leaders import revise

    ledger.reader.verified(doc, rep)
    revised = revise(doc, rep, stats)
    if revised is rep:
        revised = lower_leaders(doc, rep, stats)
    if revised is rep:
        revised = stitch(doc, rep, stats)
    return revised


def index(doc, report, h):
    """Rebuild every cash identity on import and retain the witnesses for inspection."""
    output = custody.audit(doc, report, h)
    pages = {page["number"]: page for page in doc["pages"]}
    tables = report["tables"]
    for i, t in enumerate(tables):
        if "cash_reconciliation" in t["review"] or "cash_proof" in t:
            if i == 0 or not t.get("cash_proof"):
                raise ValueError("No evidence for continuation")
            previous = tables[i - 1]
            if not consecutive(pages[previous["page"]], pages[t["page"]]):
                raise ValueError("Printed sequence mismatch")
            years, bad = ledger.dates(previous, pages[previous["header_page"]])
            if (
                bad
                or not years
                or previous["page"] + 1 != t["page"]
                or previous["header_page"] != previous["page"]
                or t["columns"] != previous["columns"]
                or previous["header_word_ids"] != t["header_word_ids"]
            ):
                raise ValueError("Changed heading")
            proof = witness(
                stamp(previous["rows"], previous["page"]), stamp(t["rows"], t["page"]), years, pages
            )
            if proof != t["cash_proof"]:
                raise ValueError("Broken cash reconciliation")
            left, right = custody.Paper(pages[previous["page"]]), custody.Paper(pages[t["page"]])
            edges = annual.lanes(previous, {w.i: w for line in left.lines for w in line})
            if not edges:
                raise ValueError("Lost original column geometry")
            link, reasons = binding.binding(
                left, right, previous["rows"], t["rows"], years, proof, edges
            )
            if (
                reasons
                or t.get("caption_link") != link
                or any(t[k] != v for k, v in binding.context(right, link).items())
            ):
                raise ValueError("Changed or conflicting continuation context")
            meta = output["tables"][t["id"]]
            meta["caption_link"] = link
            meta["opening_unit"] = previous["unit"]
            meta["opening_title"] = previous["title"]
            meta["cash_proof"] = proof
            meta["period_source"] = previous["id"]
        if "leader_footing" in t:
            with localcontext() as ctx:
                ctx.prec = 160
                if total(stamp(t["rows"][:-1], t["page"]), t["rows"][-1], pages) != list(
                    range(len(t["columns"]))
                ):
                    raise ValueError("Changed leader footing")
    return output
