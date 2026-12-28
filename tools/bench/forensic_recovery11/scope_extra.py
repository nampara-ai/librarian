"""Separate development replay for explicit parent scope and qualified US dollars.

Preserve the original lookup and metadata. Require the entire physical heading,
including the scope suffix and the currency word missing from a partial unit.
"""

import re
import sys
from datetime import datetime
from itertools import pairwise
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
from forensic_recovery11 import scope  # noqa: E402

p = scope.p
norm = scope.ledger.norm
PARENT = re.compile(r"(.+) \(parent company only\)", re.I)
UNIT = re.compile(
    r"\((?:(u\.s\.|us|united states) )?dollars in (thousands|millions|billions|trillions)\)", re.I
)
DATE = re.compile(r"(?:(?:for )?(?:the )?)?(?:fiscal )?years? ended ([a-z]+ \d{1,2}),?", re.I)


def require(test):
    if not test:
        raise ValueError("Unconfirmed statement scope")


def evidence(doc, idx, row, t, issuer, unit):
    require(
        doc["source_blake3"] == idx["source_blake3"]
        and not idx["limits"]
        and not idx["withheld_count"]
    )
    require(
        row["page"] == t["page"] == t["header_page"]
        and not t.get("ownership_review")
        and "context_overlaps_previous_table" not in t["review"]
    )
    require(sum(x["page"] == row["page"] for x in idx["tables"].values()) == 1)
    require(not scope.NONMONEY.search(row["label"]))
    page = next(pg for pg in doc["pages"] if pg["number"] == row["page"])
    paper = scope.paper_for(page)
    lines = paper.lines
    require(bool(lines))
    start = int(norm(p.text(lines[0])) in {"table of contents", "index"})
    require(len(lines) > start + 4)
    company, schedule, period, band = lines[start : start + 4]
    who = p.text(company)
    require(norm(who) == norm(issuer))
    suffix = PARENT.fullmatch(who)
    owner = suffix.group(1) if suffix else who
    require(re.fullmatch(r"[\w&.,'’ -]+", owner) and not scope.EXCLUDE.search(owner))
    require(len(owner.split()) >= 2 and scope.ENDING.fullmatch(owner.split()[-1]))
    require(
        sum(bool(scope.ENDING.fullmatch(w)) for w in owner.split() if w.lower() != "subsidiaries")
        <= 1
    )
    if suffix:
        require(
            "subsidiaries" not in norm(owner)
            and re.fullmatch(r"(?:condensed )?statements? of cash flows?", p.text(schedule), re.I)
        )
    else:
        require(
            re.fullmatch(r"(?:consolidated )?statements? of cash flows?", p.text(schedule), re.I)
        )
    match = DATE.fullmatch(p.text(period))
    require(match)
    datetime.strptime(match.group(1) + " 2000", "%B %d %Y")
    yrs = scope.pipeline.ownership.period(t, paper)
    require(len(yrs) >= 2 and [w.i for w in band[-len(yrs) :]] == list(yrs))
    years = [page["words"][i]["text"] for i in yrs]
    require(all(re.fullmatch(r"(?:19|20)\d{2}", y) for y in years))
    require(all(int(a) == int(b) + 1 for a, b in pairwise(years)))
    marks = band[: -len(yrs)]
    raw = p.text(marks)
    scale = UNIT.fullmatch(raw)
    require(scale and (suffix or scale.group(1)) and norm(unit) == norm(scale.group(2)))
    require(t.get("period_stub") == raw)
    prefix = [w.i for line in lines[: start + 2] for w in line]
    require(t["title"] == " | ".join(p.text(line) for line in lines[: start + 2]))
    marks_used = marks
    if t["unit"] != raw:
        # A lost single country token is recoverable only from the same unabridged
        # printed stub. Every surviving word must match the original projection.
        require(
            scale.group(1) and marks[0].t == "(" + scale.group(1) and t["unit"] == p.text(marks[1:])
        )
        marks_used = marks[1:]
    require(t["context_word_ids"] == prefix + p.ids(marks_used))
    require(
        t["heading_unit"]
        == dict(original_context=prefix, original_unit="", page=t["page"], words=p.ids(marks_used))
        if "heading_unit" in t
        else t["unit"] == raw
    )
    first = min(
        paper.which[i]
        for r in idx["rows"]
        if r["table"] == row["table"]
        for c in r["cells"]
        for i in c["words"]
    )
    require(start + 4 <= first <= start + 5)
    if first == start + 5:
        require(
            re.fullmatch(
                r"(?:cash flows? from )?operating activities:?", p.text(lines[first - 1]), re.I
            )
        )
    require(
        all(page["words"][w.i].get("origin") == "native" for line in lines[:first] for w in line)
    )
    require(
        all(
            0 < b[0].y - a[0].y <= 4 * max(a[0].em, b[0].em)
            for a, b in pairwise(lines[start:first])
        )
    )
    for line in (company, schedule, period, marks):
        require(all(b.left - a.r <= 3 * max(a.em, b.em) for a, b in pairwise(line)))
    require(
        all(0 <= c["column"] < len(years) and c["year"] == years[c["column"]] for c in row["cells"])
    )
    require(len({c["column"] for c in row["cells"]}) == len(row["cells"]))
    return dict(
        page=t["page"],
        issuer=who,
        issuer_words=p.ids(company),
        statement=p.text(schedule),
        statement_words=p.ids(schedule),
        scale=raw,
        scale_words=p.ids(marks),
        uniform=True,
        years=years,
        explicit_us_dollars=bool(scale.group(1)),
        parent_only=bool(suffix),
        period_words=p.ids(period),
        year_words=list(yrs),
    )


def lookup(doc, idx, label, *, issuer, unit, row_address=None):
    """Try the frozen API first and retain its native signed guards for every arm."""
    try:
        return scope.lookup(doc, idx, label, issuer=issuer, unit=unit, row_address=row_address)
    except ValueError:
        answer = scope.pipeline.lookup(idx, label, row_address=row_address)
        proof = evidence(doc, idx, answer["row"], answer["scope"], issuer, unit)
        return dict(answer, printed_caption=proof)
