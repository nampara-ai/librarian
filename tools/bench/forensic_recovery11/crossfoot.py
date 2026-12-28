"""Independent operating cash proof for a verified index, including fragmented headings.

The original answer is preserved intact. This experimental adjunct can attest
two accounts. It emits a separate physical record and never imputes an amount.
"""

import re
import sys
from itertools import pairwise
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
from forensic_recovery11 import owner11 as o  # noqa: E402

a, p, need, flat, text, scope = o.a, o.p, o.need, o.flat, o.text, o.scope
DIGITS = re.compile(r"(?:0|[1-9]\d{0,2}(?:,\d{3})+|[1-9]\d*)")
NET = re.compile(r"net (?:income|earnings)", re.I)
OPERATING = re.compile(
    r"net cash (?:from|(?:\(?(?:provided by|used in)\)? ){0,1}\(?(?:provided by|used in)\)?) operating activities",
    re.I,
)
PARENT = re.compile(
    r"(?:note )?\d+[.:]? (?:[-–] )?(?:(?:condensed )?financial (?:information|statements) [-–] parent company only|parent company (?:financial information|financial statements))",
    re.I,
)
GROUP = re.compile(r"(.+) and (?:its )?subsidiar(?:y|ies)", re.I)


def annual_tail(raw, years):
    m = o.ANNUAL.fullmatch(raw)
    need(m)
    o.datetime.strptime(m.group(1) + " 2000", "%B %d %Y")
    need(
        re.fullmatch(r"(?: (?:and )?\d{4},?)+", m.group(2))
        and re.findall(r"\d{4}", m.group(2)) == years
    )


def company(line, group):
    need(a.tight([line]))
    # A superscript ordinal often occupies a separate source token.
    name = re.sub(r"^(\d+) (st|nd|rd|th) ", r"\1\2 ", text(line), flags=re.I)
    return o.legal(name, group)


def boundary(doc, pg, lines, title, first, years):
    head = flat(lines[title])
    if head.startswith("consolidated "):
        need(o.SHEET.fullmatch(head))
        if title == 1:
            issuer = 0
        else:
            need(title == 0 and first >= 5 and scope.UNIT.fullmatch(text(lines[1])))
            issuer = 2
        return dict(
            role="consolidated",
            issuer=company(lines[issuer], True),
            issuer_page=pg["number"],
            issuer_words=p.ids(lines[issuer]),
        ), issuer
    pos = o.unique(i for i, x in enumerate(doc["pages"]) if x is pg)
    need(pos > 0)
    before = doc["pages"][pos - 1]
    need(before["number"] + 1 == pg["number"])
    prior = scope.paper_for(before).lines
    need(len(prior) > 8 and a.native(before, prior) and a.native(pg, [lines[-1]]))
    # A local parent caption or the exact running group heading repeated across the break.
    local = title == 2 and re.fullmatch(r"\(parent (?:company )?only\)", flat(lines[1]))
    need(title in (2, 3) and list(map(flat, prior[:title])) == list(map(flat, lines[:title])))
    if local:
        need(o.SHEET.fullmatch(head))
        who = company(prior[0], False)
        names = prior[0]
        k = 1
    else:
        banner = o.unique(
            i for i in range(2) if flat(lines[i]) == "notes to consolidated financial statements"
        )
        raw = prior[1 - banner]
        need(GROUP.fullmatch(text(raw)))
        end = o.unique(i for i, w in enumerate(raw) if w.t.lower() == "and" and w is not raw[0])
        names = raw[:end]
        who = company(names, False)
        if title == 3:
            need(
                re.fullmatch(r"[a-z]+ \d{1,2}, \d{4} and \d{4}", flat(lines[2]))
                and re.findall(r"\d{4}", flat(lines[2])) == years[:2]
            )
        k = o.unique(i for i, line in enumerate(prior) if PARENT.fullmatch(text(line)))
        need(k >= title)
    expected = head.replace("cash flows", "income")
    if " - years ended " in head:
        need(re.fullmatch(r"(?:condensed )?statements of cash flows", head.split(" - ", 1)[0]))
        annual_tail(head.split(" - ", 1)[1], years)
    elif head.startswith("a summary of the "):
        m = re.fullmatch(
            r"a summary of the statements of cash flows (for the years? ended .+) is as follows:",
            head,
        )
        need(m)
        annual_tail(m.group(1), years)
    else:
        need(o.SHEET.fullmatch(head))
    j = o.unique(i for i, lx in enumerate(prior) if flat(lx) == expected)
    need(k < j < len(prior) - 2)
    need(
        all(
            not o.NUMBERED.search(text(x))
            and not o.CHANGE.search(text(x))
            and "cash flows" not in flat(x)
            for x in prior[k + 1 : -1]
        )
    )
    need(flat(prior[-2]) == flat(lines[first]) and flat(prior[-2]).startswith("net income "))
    need(
        list(map(flat, prior[j + 1 : j + first - title - 1]))
        == list(map(flat, lines[title + 1 : first - 1]))
    )
    m, x, prev = o.folio(before, prior[-1], who)
    n, y, now = o.folio(pg, lines[-1], who)
    need(m == n and x + 1 == y)
    return dict(
        role="parent",
        issuer=who,
        issuer_page=before["number"],
        issuer_words=p.ids(names),
        note_words=p.ids(prior[k]),
        old_folio=prev,
        folio=now,
        old_income=p.ids(prior[-2]),
        new_income=p.ids(lines[first]),
        prior_header=a.ids(prior[j : j + first - title - 1]),
    ), None


def physical(doc, idx, t):
    need(idx["source_blake3"] == doc["source_blake3"] and not idx["limits"])
    need(
        t["page"] == t["header_page"]
        and not t.get("ownership_review")
        and "context_overlaps_previous_table" not in t["review"]
    )
    pg = o.unique(x for x in doc["pages"] if x["number"] == t["page"])
    lines = scope.paper_for(pg).lines
    title = o.unique(
        i
        for i, line in enumerate(lines[:8])
        if re.search(r"\bstatements? of cash flows\b", flat(line))
    )
    op = o.unique(
        i
        for i, line in enumerate(lines[title + 1 : title + 7], title + 1)
        if re.fullmatch(r"cash flows? from operating activities:?", flat(line))
    )
    first = op + 1
    need(first < len(lines) and a.native(pg, lines[: first + 1]) and a.tight([lines[title]]))
    need(
        all(
            0 < b[0].y - x[0].y <= 5 * max(x[0].em, b[0].em)
            for x, b in pairwise(lines[title : first + 1])
        )
    )
    band = o.unique(
        line
        for line in lines[title + 1 : op]
        if len(line) >= 2 and all(re.fullmatch(r"(?:19|20)\d\d", x.t) for x in line[-2:])
    )
    yy = [w for w in band if re.fullmatch(r"(?:19|20)\d\d", w.t)]
    years = [w.t for w in yy]
    need(
        2 <= len(yy) <= 6
        and yy == band[-len(yy) :]
        and all(int(x) == int(y) + 1 for x, y in pairwise(years))
    )
    need(all(v.x - u.x > 4 * max(u.em, v.em) for u, v in pairwise(yy)))
    cert, issuer = boundary(doc, pg, lines, title, first, years)
    inner = [line for n, line in enumerate(lines[title + 1 : op], title + 1) if n != issuer]
    dates, unit, marks = o.header(inner, p.ids(yy))
    need(
        dates == years
        and (t["unit"] == text(marks) or (not t["unit"] and t.get("period_stub") == text(marks)))
    )
    paths = t["header_word_ids"]
    need(len(paths) == len(yy))
    for word, path in zip(yy, paths, strict=True):
        need(
            path
            and path[-1] == [word.i]
            and all(set(g) <= set(p.ids(lines[title])) for g in path[:-1])
        )
    return (
        pg,
        lines,
        first,
        yy,
        dict(
            **cert,
            page=t["page"],
            statement_words=p.ids(lines[title]),
            unit_words=p.ids(marks),
            year_words=p.ids(yy),
            years=years,
            unit=unit,
            header=a.ids(lines[:first]),
            source=idx["source_blake3"],
            layout=idx["layout_blake3"],
        ),
    )


def amounts(line, yy):
    """A complete row of aligned, signed integer tokens. Keep a dash unvalued."""
    step = min(v.x - w.x for w, v in pairwise(yy))
    cut = yy[0].x - step / 2
    label = [w for w in line if w.x < cut and w.t != "$"]
    need(label and line[: len(label)] == label)
    tokens = line[len(label) :]
    if not tokens:
        return label, []
    cells = []
    for j, year in enumerate(yy):
        need(tokens)
        currency = tokens[0].t == "$"
        need(len(tokens) > int(currency))
        w = tokens[int(currency)]
        end = int(currency) + 1
        raw = w.t
        if raw.startswith("(") and not raw.endswith(")"):
            need(len(tokens) > end and tokens[end].t == ")")
            end += 1
            raw += ")"
        negative = raw.startswith("(") and raw.endswith(")")
        number = raw[1:-1] if negative else raw
        value = None
        if raw not in {"-", "–", "\u2014"}:
            need(len(number) <= 24 and DIGITS.fullmatch(number))
            value = str(int(number.replace(",", "")) * (-1 if negative else 1))
        if currency:
            need(tokens[0].r <= w.left and 0 < w.x - tokens[0].x < step)
        need(all(abs(t.x - year.x) < step / 2 for t in tokens[int(currency) : end]))
        cells.append(dict(words=p.ids(tokens[:end]), value=value, year=year.t, column=j, right=w.r))
        tokens = tokens[end:]
    need(not tokens)
    return label, cells


def proof(page, lines, first, yy):
    rows = []
    heading = []
    for j in range(first, min(first + 48, len(lines))):
        line = lines[j]
        need(
            a.native(page, [line])
            and not o.NUMBERED.search(text(line))
            and not o.CHANGE.search(text(line))
        )
        # Preamble often wraps into the first numeric lane.
        if len(rows) == 1 and len(heading) < 3 and not re.search(r"[0-9$]", text(line)):
            heading.append(line)
            continue
        label, cells = amounts(line, yy)
        need(cells and not re.search(r"[0-9$%]", text(label)))
        rows.append((label, cells))
        if OPERATING.fullmatch(text(label)):
            break
    need(
        4 <= len(rows) <= 48
        and NET.fullmatch(text(rows[0][0]))
        and OPERATING.fullmatch(text(rows[-1][0]))
    )
    need(
        re.fullmatch(
            r"adjustments to reconcile net income to (?:net )?cash (?:provided by|used in)(?: \(used in\))? operating activities:?",
            text([w for line in heading for w in line]),
            re.I,
        )
    )
    subtotal = flat(rows[-2][0]) == "total adjustments"
    operands = rows[1:-2] if subtotal else rows[1:-1]
    need(
        len(operands) >= 2
        and all(
            not re.search(
                r"\b(?:total|subtotal|net income|operating activities)\b", flat(label_words)
            )
            for label_words, _ in operands
        )
    )
    for i, year in enumerate(yy):
        edges = [c[i]["right"] for _, c in rows]
        need(max(edges) - min(edges) <= year.em)
        delta = sum(int(c[i]["value"] or 0) for _, c in operands)
        need(delta and all(rows[j][1][i]["value"] is not None for j in (0, -1)))
        if subtotal:
            need(rows[-2][1][i]["value"] == str(delta))
        need(int(rows[0][1][i]["value"]) + delta == int(rows[-1][1][i]["value"]))
    return rows


def lookup(doc, idx, label, *, issuer, role, unit, row_address=None):
    """Issue a distinct, addressed evidence result. Never mutate the reader view."""
    base = scope.pipeline.lookup(idx, label, row_address=row_address)
    r = base["row"]
    need(row_address == r["address"] and r["page"] == base["scope"]["page"])
    page, lines, first, yy, cert = physical(doc, idx, base["scope"])
    need(
        cert["issuer"].casefold() == issuer.casefold()
        and cert["role"] == role
        and cert["unit"] == unit.casefold()
    )
    source_line = scope.paper_for(page).which[r["label_words"][0]]
    need(first <= source_line < first + 64)
    # Require the actual full account and all signed endpoint marks in order.
    full_label, observed = amounts(lines[source_line], yy)
    need(p.ids(full_label) == r["label_words"] and flat(full_label) == r["label"].casefold())
    need(len(observed) == len(yy) and all(c["value"] is not None for c in observed))
    need(len({c["column"] for c in r["cells"]}) == len(r["cells"]))
    for c in r["cells"]:
        need(0 <= c["column"] < len(yy))
        w = observed[c["column"]]
        need(c["value"] == w["value"] and c["words"] == w["words"])
    proof_row = None
    if all(c["year"] for c in r["cells"]):
        need(
            scope.pipeline.ownership.period(base["scope"], scope.paper_for(page))
            == tuple(p.ids(yy))
        )
        need(
            len(r["cells"]) == len(yy)
            and (NET.fullmatch(r["label"]) or OPERATING.fullmatch(r["label"]))
        )
        need(
            all(
                c["year"] == y.t and c["column"] == k
                for k, (c, y) in enumerate(zip(r["cells"], yy, strict=True))
            )
        )
        line = scope.paper_for(page).which[r["label_words"][0]]
        need(first <= line < first + 64 and a.native(page, lines[first : line + 1]))
        need(
            all(
                not o.NUMBERED.search(text(x)) and not o.CHANGE.search(text(x))
                for x in lines[first : line + 1]
            )
        )
        need(all(set(c["words"]) <= set(p.ids(lines[line])) for c in r["cells"]))
        return dict(basis=base, certificate=cert, attested=r)
    # A fragment of narrative text appears in the column path. Physical annual
    # stubs and arithmetic are independently required for a repair candidate.
    need(all(c["year"] is None and not c["review"] for c in r["cells"]))
    need(any(len(g) > 1 for g in base["scope"]["header_word_ids"]))
    rows = proof(page, lines, first, yy)
    for lab, cells in [rows[0], rows[-1]]:
        if p.ids(lab) == r["label_words"]:
            need(flat(lab) == r["label"].casefold())
            proof_row = cells
    need(proof_row and len({c["column"] for c in r["cells"]}) == len(r["cells"]))
    for c in r["cells"]:
        need(0 <= c["column"] < len(yy))
        hit = proof_row[c["column"]]
        need(hit["value"] == c["value"] and hit["words"] == c["words"])
    added = set(i for c in proof_row for i in c["words"])
    need(
        not any(
            added.intersection(
                other["label_words"] + [i for c in other["cells"] for i in c["words"]]
            )
            for other in idx["rows"]
            if other["page"] == r["page"] and other["address"] != r["address"]
        )
    )
    cert["arithmetic"] = [dict(label_words=p.ids(lab), cells=c) for lab, c in rows]
    # Do not reuse cell identifiers from an earlier interpretation.
    attested = dict(
        page=r["page"],
        label=r["label"],
        label_words=r["label_words"],
        basis_address=r["address"],
        cells=[{k: c[k] for k in ("value", "words", "year", "column")} for c in proof_row],
    )
    return dict(basis=base, certificate=cert, attested=attested)
