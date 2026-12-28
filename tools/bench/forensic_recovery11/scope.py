"""Independent proof of issuer, annual period and scale on a single physical schedule.

The input is a verified research index. This optional scope check leaves ordinary
lookup semantics unchanged. A unit denotes scale. No ISO currency is inferred.
"""

import re
import sys
from collections import Counter
from itertools import pairwise
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
from forensic_receipts import pipeline  # noqa: E402

ledger = pipeline.ledger
paper_for = pipeline.cash.custody.Paper
p = pipeline.cash.p
STATEMENT = re.compile(
    r"(?:(?:consolidated|combined|condensed) )*statements? of (cash flows?|comprehensive income|operations|income|earnings)(?: \(continued\))?",
    re.I,
)
ENDING = re.compile(
    r"(?:inc\.?|corp\.?|corporation|company|plc|llc|limited|ltd\.?|l\.?p\.?|bancorp|trust|subsidiaries)",
    re.I,
)
EXCLUDE = re.compile(
    r"\b(?:to|from|division|former(?:ly)?|successor|related|parent|subsidiary|due|on behalf|by|for|note|source|issued|regarding|including|auditor|income|earnings|cash flows?|statements?)\b",
    re.I,
)
UNIT = re.compile(
    r"\((?:(?:(?:dollar amounts?|amounts?|dollars?|usd|\$) )?in )?(thousands?|millions?|billions?|trillions?)\)",
    re.I,
)
DATE = re.compile(
    r"(?:(?:for )?(?:the )?(?:fiscal )?years? (?:ending|ended)(?: [a-z]+ \d{1,2},?)?)?", re.I
)
NONMONEY = re.compile(
    r"(?:%|\b(?:per (?:share|unit)|eps|basic|diluted|weighted.average|shares? outstanding|ratio|percentage|margin|percent|rate|quantity|number of|volume)\b)",
    re.I,
)


def title(lines):
    """Split a wrapped statement at a token boundary, retaining its physical words."""
    start = int(p.text(lines[0]).casefold() in {"index", "table of contents"})
    if len(lines) < start + 2:
        return None
    line = lines[start]
    issuer_end = next(
        (
            j
            for j, w in enumerate(line)
            if w.t.lower() in {"consolidated", "combined", "condensed", "statement", "statements"}
        ),
        len(line),
    )
    who = line[:issuer_end]
    if not (2 <= len(who) <= 20):
        return None
    issuer = p.text(who)
    if EXCLUDE.search(issuer) or not re.fullmatch(r"[\w&.,'’()/ -]+", issuer):
        return None
    if (
        sum(bool(ENDING.fullmatch(w.t)) for w in who if w.t.lower() != "subsidiaries") > 1
        or any(b.left - a.r > 3 * max(a.em, b.em) for a, b in pairwise(who))
        or any(
            w.t[:1].islower() and w.t.lower() not in {"and", "of", "the", "subsidiaries"}
            for w in who
        )
    ):
        return None
    body = line[issuer_end:]
    for stop in range(start + 1, min(len(lines), start + 3) + 1):
        name = p.text(body)
        if STATEMENT.fullmatch(name):
            return start, stop, who, body
        if stop < len(lines):
            body = body + lines[stop]
    return None


def heading(page, meta, first_body):
    if (
        meta["page"] != meta["header_page"]
        or meta["page"] != page["number"]
        or meta.get("ownership_review")
        or "context_overlaps_previous_table" in meta["review"]
    ):
        return None
    paper = paper_for(page)
    if not paper.lines or not first_body:
        return None
    parts = title(paper.lines)
    if not parts:
        return None
    start, stop, who, statement = parts
    years = pipeline.ownership.period(meta, paper)
    if not years or len({paper.which[i] for i in years}) != 1:
        return None
    y = paper.which[years[0]]
    first = min(paper.which[i] for i in first_body)
    if not (stop <= y < first <= stop + 8):
        return None
    annual = [paper.words[i]["text"] for i in years]
    if not all(re.fullmatch(r"(?:19|20)\d{2}", t) for t in annual):
        return None
    block = paper.lines[start:first]
    if any(paper.words[w.i].get("origin") != "native" for line in block for w in line) or any(
        not 0 < b[0].y - a[0].y <= 4 * max(a[0].em, b[0].em) for a, b in pairwise(block)
    ):
        return None
    # Limit accepted evidence to one contiguous, native annual block.
    if not all(0 <= w.left <= w.r <= page["width"] for line in block for w in line):
        return None
    declarations = []
    dates = []
    for n, line in enumerate(paper.lines[stop:first], stop):
        rest = list(line)
        if n == y:
            if [w.i for w in rest[-len(years) :]] != list(years):
                return None
            rest = rest[: -len(years)]
        has_unit = pipeline.ownership.scales(p.text(rest))
        if has_unit:
            end = next((j for j, w in enumerate(rest, 1) if w.t.endswith(")")), 0)
            if not end:
                return None
            phrase = rest[:end]
            txt = p.text(phrase)
            m = UNIT.fullmatch(txt)
            if not m and not re.fullmatch(
                r"\(in (?:thousands|millions|billions), except (?:share and )?per share (?:data|amounts)\)",
                txt,
                re.I,
            ):
                return None
            declarations.append((phrase, bool(m)))
            rest = rest[end:]
            if re.fullmatch(r"\(note \d+\)", p.text(rest), re.I):
                rest = []
        raw = p.text(rest)
        if not raw:
            continue
        if n > y:
            if not re.fullmatch(
                r"(?:cash flows? from )?(?:operating|investing|financing) activities:?", raw, re.I
            ):
                return None
            continue
        if (
            dates
            and n > stop
            and re.fullmatch(r"[A-Za-z]+ \d{1,2},?", raw)
            and DATE.fullmatch(p.text(paper.lines[n - 1]) + " " + raw)
        ):
            dates[-1] = dates[-1] + " " + raw
            continue
        # A repeated annual list in the caption must agree with the actual lanes.
        listed = re.findall(r"\b(?:19|20)\d{2}\b", raw)
        if listed and listed != annual:
            return None
        if not DATE.fullmatch(re.sub(r"(?:,? (?:and )?(?:19|20)\d{2})+$", "", raw)):
            return None
        dates.append(raw)
    if len(dates) > 1 or len(declarations) != 1:
        return None
    scale, uniform = declarations[0]
    return dict(
        page=page["number"],
        issuer=p.text(who),
        statement=p.text(statement),
        issuer_words=p.ids(who),
        statement_words=p.ids(statement),
        scale_words=p.ids(scale),
        scale=p.text(scale),
        uniform=uniform,
        years=annual,
    )


def attach(doc, report, idx, stats):
    """Fill empty captions only. Mixed-scale statements receive issuer evidence alone."""
    if idx["limits"] or report["limits"]:
        return idx
    if not (
        idx["source_blake3"] == report["source_blake3"] == doc["source_blake3"]
        and idx["layout_blake3"] == report["layout_blake3"]
    ):
        raise ValueError("Mismatched source")
    pages = {page["number"]: page for page in doc["pages"]}
    occupied = Counter(t["page"] for t in report["tables"] + report["withheld"])
    local = Counter(t["page"] for t in idx["tables"].values())
    changes = {}
    for t in report["tables"]:
        number = t["page"]
        k = t["id"]
        meta = idx["tables"].get(k)
        if (
            not meta
            or occupied[number] != 1
            or local[number] != 1
            or meta["header_word_ids"] != t["header_word_ids"]
            or meta["columns"] != t["columns"]
            or any(
                obj.get(key) for obj in (meta, t) for key in ("unit", "title", "context_word_ids")
            )
            or not t["rows"]
        ):
            continue
        ids = [i for g in t["rows"][0]["word_ids"] for i in g]
        proof = heading(pages[number], meta, ids) if ids else None
        if not proof or not ENDING.fullmatch(proof["issuer"].split()[-1]):
            continue
        ids = proof["issuer_words"] + proof["statement_words"]
        unit = ""
        if proof["uniform"]:
            unit = proof["scale"]
            ids += proof["scale_words"]
        changes[k] = dict(
            meta,
            title=proof["issuer"] + " | " + proof["statement"],
            unit=unit,
            context_word_ids=ids,
            printed_caption=proof,
        )
        stats["printed_caption"] += 1
        stats["uniform_scale" if unit else "qualified_scale"] += 1
    if not changes:
        return idx
    out = dict(idx, tables={**idx["tables"], **changes})
    if "view_digest" in idx:
        out["view_digest"] = ledger.digest(
            [idx["base_projection"], idx["rows"], out["tables"], idx["unresolved_accounts"]]
        )
    return out


def lookup(doc, idx, label, *, issuer, unit, row_address=None):
    """Require explicit issuer and scale in addition to an existing accepted lookup."""
    answer = pipeline.lookup(idx, label, row_address=row_address)
    row, meta = answer["row"], answer["scope"]
    if (
        doc["source_blake3"] != idx["source_blake3"]
        or idx["limits"]
        or row["page"] != meta["page"]
        or NONMONEY.search(row["label"])
        or sum(t["page"] == row["page"] for t in idx["tables"].values()) != 1
    ):
        raise ValueError("Ineligible monetary context")
    page = next(pg for pg in doc["pages"] if pg["number"] == row["page"])
    first = [
        i for r in idx["rows"] if r["table"] == row["table"] for c in r["cells"] for i in c["words"]
    ]
    proof = heading(page, meta, first)
    if (
        not proof
        or not proof["uniform"]
        or ledger.norm(issuer) != ledger.norm(proof["issuer"])
        or ledger.norm(issuer) not in [ledger.norm(s) for s in meta["title"].split("|")]
        or not set(proof["issuer_words"] + proof["scale_words"]) <= set(meta["context_word_ids"])
        or ledger.norm(unit) != ledger.norm(UNIT.fullmatch(proof["scale"]).group(1))
        or ledger.norm(proof["scale"]) != ledger.norm(meta["unit"])
        or any(
            not 0 <= c["column"] < len(proof["years"]) or c["year"] != proof["years"][c["column"]]
            for c in row["cells"]
        )
        or len({c["column"] for c in row["cells"]}) != len(row["cells"])
    ):
        raise ValueError("Unverified issuer, period or scale")
    return dict(answer, printed_caption=proof)
