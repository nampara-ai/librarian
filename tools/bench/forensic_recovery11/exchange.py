"""Attest a monetary exchange effect with two cash identities and a prior-period carry."""

import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
from forensic_recovery11 import owner11 as o  # noqa: E402

need, scope = o.need, o.scope
CASH = r"cash(?:,? (?:and )?cash equivalents)?(?:,? and restricted cash)?"
EFFECT = re.compile(rf"effects? of (?:foreign )?exchange rate changes(?: on {CASH})?", re.I)
FLOW = re.compile(
    r"(?:net )?cash (?:flows? )?(?:provided by |used (?:in|for) |\(used (?:in|for)\) |\(provided by\) ){1,2}(operating|investing|financing) activities",
    re.I,
)
MOVE = re.compile(
    rf"(?:net )?(?:\(?(?:decrease|increase|change)\)? ){{1,2}}in ({CASH})(?: for the year)?", re.I
)
BALANCE = re.compile(rf"({CASH}) at (?:the )?(beginning|end) of (?:the )?(year|period)", re.I)


def validate(values, inside):
    operating, investing, financing, exchange, movement, opening, closing = values
    checks = []
    for col in zip(*values, strict=True):
        op, inv, fin, fx, move, start, end = col
        need(fx and op + inv + fin + (fx if inside else 0) == move)
        need(start + move + (0 if inside else fx) == end)
        checks.append(True)
    need(len(checks) >= 2 and opening[:-1] == closing[1:])


def lookup(doc, idx, label, *, row_address, issuer, unit):
    base = scope.pipeline.lookup(idx, label, row_address=row_address)
    fx = base["row"]
    need(row_address == fx["address"] and EFFECT.fullmatch(fx["label"]))
    t = fx["table"]
    rows = [r for r in idx["rows"] if r["table"] == t]
    pos = o.unique(i for i, r in enumerate(rows) if r == fx)
    op, inv, fin = [
        o.unique(
            j
            for j, r in enumerate(rows)
            if (m := FLOW.fullmatch(r["label"])) and m[1].lower() == section
        )
        for section in ("operating", "investing", "financing")
    ]
    need(op < inv < fin and pos in (fin + 1, fin + 2) and fin + 4 < len(rows))
    inside = pos == fin + 1
    movement = fin + (2 if inside else 1)
    move = MOVE.fullmatch(rows[movement]["label"])
    start, end = [BALANCE.fullmatch(r["label"]) for r in rows[fin + 3 : fin + 5]]
    need(
        move
        and start
        and end
        and start[2].lower() == "beginning"
        and end[2].lower() == "end"
        and start[3].lower() == end[3].lower()
    )
    need(len({m[1].lower().replace(",", "") for m in (move, start, end)}) == 1)
    ordered = [op, inv, fin, pos, movement, fin + 3, fin + 4]
    picks = [rows[i] for i in ordered]
    page = o.unique(pg for pg in doc["pages"] if pg["number"] == fx["page"])
    paper = scope.paper_for(page)
    proof = None
    values = []
    used = set()
    lines = {}
    for j, r in zip(ordered, picks, strict=True):
        if j != pos:
            answer = scope.lookup(
                doc, idx, r["label"], issuer=issuer, unit=unit, row_address=r["address"]
            )
            need(r == answer["row"] and answer["scope"] == base["scope"])
            this = answer["printed_caption"]
            need(proof is None or proof == this)
            proof = this
        need(r["page"] == fx["page"] and proof and "cash flows" in proof["statement"].lower())
        need(len(r["cells"]) == len(proof["years"]))
        nums = []
        for i, c in enumerate(r["cells"]):
            need(c["column"] == i and c["year"] == proof["years"][i] and not c["review"])
            need(not used.intersection(c["words"]) and re.fullmatch(r"-?\d{1,19}", c["value"]))
            used.update(c["words"])
            nums.append(int(c["value"]))
        ids = [i for c in r["cells"] for i in c["words"]]
        line = o.unique({paper.which[i] for i in ids})
        lines[j] = line
        # The terminal identity chain must be printed together, without a skipped row.
        if j >= fin:
            body = paper.lines[line]
            need(o.a.native(page, [body]) and o.p.ids(body) == r["label_words"] + ids)
            need(o.text(body[: len(r["label_words"])]).casefold() == r["label"].casefold())
        values.append(tuple(nums))
    for j in range(fin, fin + 4):
        gap = lines[j + 1] - lines[j]
        if gap == 2 and j == pos and inside:
            summary = paper.lines[lines[j] + 1]
            need(o.flat(summary) == "summary" and o.a.native(page, [summary]))
        else:
            need(gap == 1)
    need(lines[op] < lines[inv] < lines[fin])
    validate(values, inside)
    return dict(
        base,
        printed_caption=proof,
        cash_evidence=dict(
            included_in_movement=inside,
            addresses=[r["address"] for r in picks],
            year_count=len(values[0]),
        ),
    )
