"""Optional cash flow caption evidence on a source-bound, verified reader11 index.

Accept a matching consolidated running header or an explicit parent-only note
continued across two numbered pages. Emit the note separately with its own page
and word IDs. Never transfer ownership by comparing accounting values alone.
"""

import re
import sys
from datetime import datetime
from itertools import pairwise
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
from forensic_recovery11 import scope_extra as extra  # noqa: E402

scope = extra.scope
p = scope.p
require = extra.require
NOTE = re.compile(
    r"Note (\d+)[.:]? (?:[-–] )?(?:Condensed )?(?:Financial (?:Information|Statements)|Statements) \(Parent Company Only\)",
    re.I,
)
BREAK = re.compile(
    r"^(?:note\s+\d+\b|part [ivx]+\b|item \d|schedule [ivx]+\b)|\b(?:consolidated|combined|guarantors?|standalone|unconsolidated|subsidiary only|parent company only|excluding|except for|segment|division|discontinued operations|different basis|subsidiaries only)\b",
    re.I,
)


def native(page, block):
    return all(
        line
        and all(
            page["words"][w.i].get("origin") == "native" and 0 <= w.left <= w.r <= page["width"]
            for w in line
        )
        for line in block
    )


def ids(block):
    return [w.i for line in block for w in line]


def tight(lines):
    return all(b.left - a.r <= 3 * max(a.em, b.em) for line in lines for a, b in pairwise(line))


def previous(doc, page, lines, start, first, last, period, years, scale):
    """Prove a single continuous note plus a separate signed income cross-check."""
    pos = next(i for i, pg in enumerate(doc["pages"]) if pg is page)
    require(pos > 0)
    before = doc["pages"][pos - 1]
    require(before["number"] + 1 == page["number"])
    prior = scope.paper_for(before).lines
    require(
        len(prior) >= 10
        and last < len(lines) - 1
        and native(before, prior)
        and native(page, lines[: last + 1] + lines[-1:])
    )
    front = int(p.text(prior[0]).lower() in {"table of contents", "index"})
    require(
        [p.text(x) for x in prior[front : front + 2]]
        == [p.text(x) for x in lines[start : start + 2]]
    )
    for pg, block in ((before, prior), (page, lines)):
        require(
            re.fullmatch(r"[0-9]{1,5}", p.text(block[-1])) and block[-1][0].y > 0.85 * pg["height"]
        )
    require(int(p.text(prior[-1])) + 1 == int(p.text(lines[-1])))
    at = front + 2
    caption = p.text(prior[at])
    match = NOTE.fullmatch(caption)
    require(match and tight(prior[front : at + 1]))
    intro = " ".join(p.text(line) for line in prior[at + 1 : -1])
    body = " ".join(p.text(line) for line in lines[first : last + 1])
    require(not BREAK.search(intro) and not BREAK.search(body))
    require(
        not any(BREAK.search(p.text(line)) for line in prior[at + 1 : -1] + lines[first : last + 1])
    )
    titles = [
        k
        for k, line in enumerate(prior)
        if re.fullmatch(
            r"Condensed Statements? of (?:Income|Earnings)(?: and Comprehensive Income)?",
            p.text(line),
            re.I,
        )
    ]
    require(len(titles) == 1)
    head = titles[0]
    require(at < head < len(prior) - 5)
    require(
        [p.text(a).casefold() for a in prior[head + 1 : head + 4]]
        == [p.text(x).casefold() for x in (period, years, scale)]
    )
    lead = " ".join(p.text(line) for line in prior[at + 1 : head])
    mention = re.search(
        r"cash flows for (?:the )?years? ended ([a-z]+ \d{1,2}),? ([\d, ]+(?:and )?\d{4})\.",
        lead,
        re.I,
    )
    require(
        mention
        and mention.group(1).casefold() == extra.DATE.fullmatch(p.text(period)).group(1).casefold()
    )
    require(re.findall(r"\b\d{4}\b", mention.group(2)) == [w.t for w in years])
    require(len(re.findall(r"cash flows for", lead, re.I)) == 1)
    for line in prior[at + 1 : -1] + lines[first : last + 1]:
        raw = p.text(line)
        if scope.pipeline.ownership.scales(raw):
            require(raw.casefold() == p.text(scale).casefold())
    item = p.text(lines[first])
    require(re.fullmatch(r"net (income|earnings)(?: \$? ?\(?[\d,.]+\)?){2,}", item, re.I))
    hits = [
        k for k in range(head + 4, len(prior) - 1) if p.text(prior[k]).casefold() == item.casefold()
    ]
    require(len(hits) == 1 and len(re.findall(r"[0-9][0-9,.]*", item)) == len(years))
    require(
        not any(
            "net income" in p.text(x).lower() or "net earnings" in p.text(x).lower()
            for x in prior[hits[0] + 1 : -1]
        )
    )
    return dict(
        page=before["number"],
        note=caption,
        note_words=p.ids(prior[at]),
        number=int(match.group(1)),
        running_words=ids(prior[front:at]),
        declaration_words=ids(prior[at + 1 : head]),
        income_header=ids(prior[head : head + 4]),
        prior_net=p.ids(prior[hits[0]]),
        current_net=p.ids(lines[first]),
        prior_folio=p.ids(prior[-1]),
        current_folio=p.ids(lines[-1]),
    )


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
    require(
        sum(v["page"] == row["page"] for v in idx["tables"].values()) == 1
        and not scope.NONMONEY.search(row["label"])
    )
    pages = [pg for pg in doc["pages"] if pg["number"] == row["page"]]
    require(len(pages) == 1)
    page = pages[0]
    paper = scope.paper_for(page)
    lines = paper.lines
    require(len(lines) > 7)
    start = int(p.text(lines[0]).lower() in {"table of contents", "index"})
    company, banner, schedule, period, band = lines[start : start + 5]
    who = p.text(company)
    require(
        len(company) >= 2
        and scope.ENDING.fullmatch(company[-1].t)
        and not scope.EXCLUDE.search(who)
    )
    require(
        re.fullmatch(r"[\w&.,'’ -]+", who)
        and sum(bool(scope.ENDING.fullmatch(w.t)) for w in company) == 1
    )
    parent = bool(
        re.fullmatch("Notes to (?:the )?Consolidated Financial Statements", p.text(banner), re.I)
    )
    if parent:
        require(re.fullmatch(r"condensed statements? of cash flows?", p.text(schedule), re.I))
        who += " (Parent Company Only)"
    else:
        require(
            p.text(banner).lower() == "consolidated financial statements"
            and re.fullmatch(r"consolidated statements? of cash flows?", p.text(schedule), re.I)
        )
    require(issuer.casefold() == who.casefold())
    match = extra.DATE.fullmatch(p.text(period))
    require(match)
    datetime.strptime(match.group(1) + " 2000", "%B %d %Y")
    yrs = scope.pipeline.ownership.period(t, paper)
    require(yrs and len(yrs) >= 2 and p.ids(band[-len(yrs) :]) == list(yrs))
    years = [w.t for w in band[-len(yrs) :]]
    require(
        all(re.fullmatch(r"(?:19|20)\d{2}", x) for x in years)
        and all(int(a) == int(b) + 1 for a, b in pairwise(years))
    )
    positions = [
        paper.which[i]
        for r in idx["rows"]
        if r["table"] == row["table"]
        for c in r["cells"]
        for i in c["words"]
    ]
    require(bool(positions))
    first, last = min(positions), max(positions)
    if parent:
        require(len(yrs) == len(band))
        marks = lines[start + 5]
        stop = start + 6
    else:
        marks = band[: -len(yrs)]
        stop = start + 5
    raw = p.text(marks)
    scale = scope.UNIT.fullmatch(raw)
    require(scale and scale.group(1).casefold() == unit.casefold() and t["unit"] == raw)
    require(first in {stop, stop + 1} and native(page, lines[:first]))
    if first > stop:
        require(
            re.fullmatch(r"(?:cash flows? from )?operating activities:?", p.text(lines[stop]), re.I)
        )
    require(tight([company, banner, schedule, period, marks]))
    require(
        all(
            0 < b[0].y - a[0].y <= 4 * max(a[0].em, b[0].em)
            for a, b in pairwise(lines[start:first])
        )
    )
    prefix = lines[: start + (3 if parent else 2)]
    require(
        t["title"] == " | ".join(p.text(x) for x in prefix)
        and t["context_word_ids"] == ids(prefix) + p.ids(marks)
    )
    require(
        t.get("heading_unit")
        == dict(original_context=ids(prefix), original_unit="", page=t["page"], words=p.ids(marks))
    )
    require(
        all(0 <= c["column"] < len(years) and c["year"] == years[c["column"]] for c in row["cells"])
        and len({c["column"] for c in row["cells"]}) == len(row["cells"])
    )
    if parent:
        require(t["header_word_ids"] == [[p.ids(period), [i], p.ids(marks)] for i in yrs])
        proof = previous(doc, page, lines, start, first, last, period, band, marks)
    else:
        require(t["period_stub"] == raw)
        proof = None
    return dict(
        page=t["page"],
        issuer=who,
        issuer_words=p.ids(company),
        running_words=p.ids(banner),
        statement=p.text(schedule),
        statement_words=p.ids(schedule),
        years=years,
        year_words=list(yrs),
        scale=raw,
        scale_words=p.ids(marks),
        period_words=p.ids(period),
        uniform=True,
        parent_only=parent,
        previous=proof,
    )


def lookup(doc, idx, label, *, issuer, unit, row_address=None):
    try:
        return extra.lookup(doc, idx, label, issuer=issuer, unit=unit, row_address=row_address)
    except ValueError:
        answer = scope.pipeline.lookup(idx, label, row_address=row_address)
        proof = evidence(doc, idx, answer["row"], answer["scope"], issuer, unit)
        return dict(answer, printed_caption=proof)
