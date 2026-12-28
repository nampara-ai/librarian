"""Prove a cash flow continuation from two independently printed page totals.

Use printed money only. A blank detail lane cannot enter the subtotal test.
"""

import re
from copy import deepcopy
from decimal import Decimal, localcontext
from itertools import pairwise, permutations

import custody

ledger = custody.ledger
p = custody.physical
annual = ledger.annual_rows
DOTS = re.compile(r"[.·]{6,}")
ACT = re.compile(r"^net\s+cash\b.*?\b(operating|investing|financing)\s+activit", re.I)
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
        if k and line[k - 1].t in annual.CASH:
            k -= 1
        tokens = line[k:end]
        val = p.parse("".join(w.t for w in tokens))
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
            em = max(line[0].em, previous[0].em)
            # A short baseline displacement, a separate line of leaders, or a
            # full-width wrapping label with a hanging indent.
            if (not stub and 0 < delta <= em) or (
                stub
                and abs(previous[0].left - stub[0].left) <= 1.5 * em
                and 0 < delta <= 2 * em
                and (
                    (len(stub) == 1 and DOTS.fullmatch(stub[0].t))
                    or (
                        previous[-1].r >= edges[0] - 1.4 * pitch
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


def total(rows, target, page):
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
            if len(terms) < 2 or value is None or sum(terms) != Decimal(value):
                return None
            ok.append(j)
    return ok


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
                for k in range(pos, min(len(right), pos + 3))
                if re.search(r"\b(?:beginning|january 1|start of)\b", right[k]["label"], re.I)
            ),
            None,
        )
        if begin is None or begin + 1 >= len(right):
            return None
        end = begin + 1
        if any("cash" not in right[idx]["label"].lower() for idx in (begin, end)) or not re.search(
            r"\b(?:end|december 31|close)\b", right[end]["label"], re.I
        ):
            return None
        moves = [
            i
            for i in range(pos, begin)
            if "cash" in right[i]["label"].lower()
            and MOVE.search(right[i]["label"])
            and not RATE.search(right[i]["label"])
        ]
        fx = [i for i in range(pos, begin) if RATE.search(right[i]["label"])]
        if len(moves) != 1 or len(moves) + len(fx) != begin - pos:
            return None
        movement = moves[0]
        d, o, z = (values(right[k]) for k in (movement, begin, end))
        if not (d and o and z):
            return None
        rate = values(right[fx[0]]) if fx else (Decimal(0),) * len(a)
        if not rate:
            return None
        before = bool(fx and fx[0] < movement)
        width = len(a)
        if len(years) != width or not 2 <= width <= 5:
            return None
        if not all(o[j] + d[j] + (0 if before else rate[j]) == z[j] for j in range(width)):
            return None
        fits = []
        # Match by activity and carry without relying on proposed x order.
        for order in permutations(range(width)):
            if not all(
                a[i] + b[i] + c[j] + (rate[j] if before else 0) == d[j] for i, j in enumerate(order)
            ):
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
            exchange=fx,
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


def stitch(doc, rep, stats):
    """Try one unambiguous adjacent cash-flow pair. Decline on loss of prior evidence."""
    if rep["limits"] or len(doc["pages"]) != 2 or len(rep["tables"]) != 1:
        return rep
    first, second = doc["pages"]
    if first["number"] + 1 != second["number"] or any(any(t["columns"]) for t in rep["withheld"]):
        return rep
    src = rep["tables"][0]
    if src["page"] != first["number"] or src["header_page"] != src["page"] or not rep["withheld"]:
        return rep
    if any(
        len(q["words"]) > p.MAX_WORDS or any(w.get("origin") != "native" for w in q["words"])
        for q in doc["pages"]
    ):
        return rep
    left, right = custody.Paper(first), custody.Paper(second)
    grid = (left.lines, left.which, {w.i: w for line in left.lines for w in line})
    years = annual.annual(deepcopy(src), *grid)
    edges = annual.lanes(src, grid[2])
    if not years or not edges or not left.year_row(src):
        return rep
    start = max(left.which[i] for g in src["header_word_ids"] for group in g for i in group)
    if not re.search(
        r"cash\s+flows?", p.text([w for line in left.lines[: start + 2] for w in line]), re.I
    ):
        return rep
    if any(
        annual.YEAR.fullmatch(w.t) and w.r >= edges[0] - (edges[1] - edges[0]) / 2
        for line in right.lines
        for w in line
    ):
        return rep
    lrows, rrows = records(left, edges, start), records(right, edges, -1)
    pages = {q["number"]: q for q in (first, second)}
    proof = witness(stamp(lrows, src["page"]), stamp(rrows, second["number"]), years, pages)
    if not proof:
        return rep
    first_new = deepcopy(src)

    # Keep existing row identity and printed token membership on all known claims.
    def anchor(row):
        return tuple(i for g in row["word_ids"] for i in g)

    orig = {anchor(r): r for r in src["rows"]}
    if len(orig) != len(src["rows"]) or not orig.keys() <= {anchor(r) for r in lrows}:
        return rep
    first_new["rows"] = [deepcopy(orig.get(anchor(r), r)) for r in lrows]
    proof2 = witness(
        stamp(first_new["rows"], src["page"]), stamp(rrows, second["number"]), years, pages
    )
    if proof2 != proof:
        return rep
    end = dict(
        page=second["number"],
        header_page=src["page"],
        columns=deepcopy(src["columns"]),
        header_word_ids=deepcopy(src["header_word_ids"]),
        review=["experimental", "carried_header", "cash_reconciliation"],
        rows=rrows,
        positions=src["positions"][:],
        context_word_ids=[],
        title="",
        unit="",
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
        unproved_lanes=len(years) - len(proof["financing_columns"]),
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
            meta = output["tables"][t["id"]]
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
