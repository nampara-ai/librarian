"""Bind a cash-flow lookup to the complete printed issuer and reporting boundary.

Research overlay on the verified reader11 index. Context is extracted independently
of the request. Exact repetition of signed net income is one continuity check.
The numbered note, its legal name, scope and uninterrupted context are required.
"""

import re
import sys
from datetime import datetime
from itertools import pairwise
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
from forensic_recovery11 import attribution as a  # noqa: E402

p, scope, need = a.p, a.scope, a.require
text = p.text
SHEET = re.compile(r"(?:(Consolidated|Condensed) )?Statements? of Cash Flows?", re.I)
OWNER = re.compile(
    r"(?:note )?\d+[.:]? (?:[-–] )?(?:\(?parent(?: company)?(?:[- ]only)?\)? (?:condensed )?financial (?:statements|information)|(?:condensed )?financial (?:statements|information) \(parent (?:company )?only\))",
    re.I,
)
NUMBERED = re.compile(
    r"^(?:note\s+\d+\b|\d+[.)] [A-Z]|part [IVX]+\b|item \d+\b|schedule [ivx]+\b)", re.I
)
CHANGE = re.compile(
    r"\b(?:segment|division|unconsolidated|guarantors?|predecessor|successor|subsidiary only|parent only|parent company only|consolidated statements?|excluding (?:the )?(?:parent|subsidiaries|company|issuer)|except for)\b",
    re.I,
)
INCOME = re.compile(
    r"(?:condensed )?statements? of (?:operations|earnings|income)(?: and comprehensive income)?",
    re.I,
)
ANNUAL = re.compile(r"(?:(?:for )?(?:the )?)?(?:fiscal )?years? ended ([a-z]+ \d{1,2}),?(.*)", re.I)
ENTITY = re.compile(r"[\w&.,'’ -]+", re.I)


def flat(line):
    return text(line).casefold()


def unique(items):
    matches = list(items)
    need(len(matches) == 1)
    return matches[0]


def legal(issuer, consolidated=False):
    core = (
        re.sub(r" and (?:its )?subsidiar(?:y|ies)$", "", issuer, flags=re.I)
        if consolidated
        else issuer
    )
    need(2 <= len(core.split()) <= 20 and ENTITY.fullmatch(core) and not scope.EXCLUDE.search(core))
    need(
        scope.ENDING.fullmatch(core.split()[-1])
        and sum(bool(scope.ENDING.fullmatch(t)) for t in core.split()) == 1
    )
    return issuer


def preface(lines):
    n = int(flat(lines[0]) in {"index", "table of contents"})
    if (
        len(lines) > n + 1
        and flat(lines[n]) == "part ii"
        and re.fullmatch(
            r"item 8\.? financial statements and supplementary data", flat(lines[n + 1])
        )
    ):
        n += 2
    return n


def header(lines, year_ids):
    """Parse every token between title and body. No conflicting year lists or scales."""
    years = unique(line for line in lines if p.ids(line[-len(year_ids) :]) == list(year_ids))
    values = [w.t for w in years[-len(year_ids) :]]
    need(len(values) >= 2 and all(re.fullmatch(r"(?:19|20)\d{2}", t) for t in values))
    need(all(int(x) == int(y) + 1 for x, y in pairwise(values)))
    scales = []
    dates = []
    for i, line in enumerate(lines):
        part = line[: -len(values)] if line is years else line
        raw = text(part)
        if not raw:
            continue
        unit = scope.UNIT.fullmatch(raw)
        if unit:
            scales.append((unit.group(1).casefold(), part))
            continue
        if i == len(lines) - 1 and re.fullmatch(
            r"(?:cash flows? (?:(?:provided by|used in|from) ))?operating activities:?", raw, re.I
        ):
            continue
        m = ANNUAL.fullmatch(raw)
        need(m)
        dates.append(datetime.strptime(m.group(1) + " 2000", "%B %d %Y").date())
        rest = m.group(2)
        need(
            not rest
            or (
                re.fullmatch(r"(?: (?:and )?\d{4},?)+", rest)
                and re.findall(r"\d{4}", rest) == values
            )
        )
    need(len(set(dates)) <= 1 and len(dates) <= 2)
    unit, marks = unique(scales)
    need(a.tight([marks]))
    return values, unit, marks


def folio(page, line, issuer):
    need(line[0].y > 0.85 * page["height"])
    if len(line) == 1:
        match = re.fullmatch(r"([a-z]+-)?(\d{1,5})", flat(line))
        need(match)
        return match.group(1), int(match.group(2)), line[0].i
    # Alternating left and right footers may also print the complete issuer.
    number = unique(w for w in [line[0], line[-1]] if re.fullmatch(r"[0-9]{1,4}", w.t))
    need(issuer.casefold() in flat(line) and "annual report" in flat(line))
    return "", int(number.t), number.i


def introduction(prior, k, local):
    title = prior[k]
    if OWNER.fullmatch(text(title)):
        need(k + 1 < len(prior) and not local)
        sentence = prior[k + 1]
        m = re.fullmatch(
            r"(?:(?:following are )?the )?condensed financial (?:statements|information) (?:of|relative to|for) (.+?)(?:[’']s)? \([“\"]?(?:the )?parent(?: company)?(?: only)?[”\"]?\)(?: for the periods indicated[:.]?| are presented below[:.]?| balance sheets (?:at|as of)|[.:])?",
            text(sentence),
            re.I,
        )
        need(m)
        who = legal(m.group(1))
        start = len(text(sentence)[: m.start(1)].split())
        words = sentence[start : start + len(who.split())]
        need(re.sub("[’']s$", "", text(words)) == who and a.tight([words]))
        return who, words
    named = re.fullmatch(
        r"note \d+[.:]? (?:[-–] )?(.+) \(parent (?:company )?only\)", text(title), re.I
    )
    need(named and len(local) >= 4 and flat(local[0]) == named.group(1).casefold())
    need(re.fullmatch(r"notes to (?:the )?consolidated financial statements", flat(local[1])))
    need([flat(x) for x in local[:4]] == [flat(x) for x in prior[:4]] and k == 3)
    need(
        len(local) == 5
        and re.fullmatch(r"condensed financial statements \(continued\)", flat(local[4]))
    )
    need(flat(prior[4]) == "condensed financial statements")
    need(re.fullmatch(r"[a-z]+ \d{1,2}, \d{4}", flat(local[2])))
    who = legal(named.group(1))
    start = len(text(title)[: named.start(1)].split())
    return who, title[start : start + len(who.split())]


def continued(doc, page, lines, n, start, first):
    pos = unique(i for i, x in enumerate(doc["pages"]) if x is page)
    need(pos > 0)
    previous = doc["pages"][pos - 1]
    need(previous["number"] + 1 == page["number"])
    prior = scope.paper_for(previous).lines
    need(len(prior) > 8 and a.native(previous, prior) and a.native(page, [lines[-1]]))
    prefix = preface(prior)
    need([flat(x) for x in lines[:n]] == [flat(x) for x in prior[:prefix]])
    k = unique(
        i
        for i, line in enumerate(prior)
        if OWNER.fullmatch(text(line))
        or re.fullmatch(r"note \d+[.:]? (?:[-–] )?.+ \(parent (?:company )?only\)", flat(line))
    )
    who, words = introduction(prior, k, lines[n:start])
    prefix1, num1, id1 = folio(previous, prior[-1], who)
    prefix2, num2, id2 = folio(page, lines[-1], who)
    need(prefix1 == prefix2 and num2 == num1 + 1)
    income = unique(i for i, line in enumerate(prior) if INCOME.fullmatch(text(line)))
    need(k < income and income + 1 < len(prior) - 1)
    for line in prior[k + 2 : -1]:
        need(
            not NUMBERED.search(text(line))
            and not CHANGE.search(text(line))
            and not SHEET.fullmatch(text(line))
        )
    band = lines[start + 1 : first]
    if band and "operating activities" in flat(band[-1]):
        band = band[:-1]
    need(
        band
        and [flat(x) for x in band] == [flat(x) for x in prior[income + 1 : income + 1 + len(band)]]
    )
    net = flat(lines[first])
    need(re.fullmatch(r"net (?:income|earnings)(?: \$? ?\(?[0-9,.]+\)?){2,}", net))
    j = unique(i for i in range(income + 1 + len(band), len(prior) - 1) if flat(prior[i]) == net)
    # Any unrelated section between income and the page break cancels linkage.
    for line in prior[j + 1 : -1]:
        need(
            re.fullmatch(
                r"(?:\(continued\)|(?:other )?comprehensive (?:income|loss)(?: \(loss\))?(?: \$? ?[0-9,.()–\u2014-]+){2,})",
                flat(line),
            )
        )
    return dict(
        issuer=who,
        issuer_page=previous["number"],
        issuer_words=p.ids(words),
        note_words=p.ids(prior[k]),
        note=text(prior[k]),
        old_folio=id1,
        folio=id2,
        old_income=p.ids(prior[j]),
        new_income=p.ids(lines[first]),
        prior_header=a.ids(prior[income : income + 1 + len(band)]),
    )


def certificate(doc, idx, table):
    t = idx["tables"][table]
    need(not idx["limits"] and doc["source_blake3"] == idx["source_blake3"])
    need(
        t["page"] == t["header_page"]
        and not t.get("ownership_review")
        and "context_overlaps_previous_table" not in t["review"]
    )
    page = unique(x for x in doc["pages"] if x["number"] == t["page"])
    need(sum(m["page"] == t["page"] for m in idx["tables"].values()) == 1)
    paper = scope.paper_for(page)
    lines = paper.lines
    positions = [
        paper.which[i]
        for r in idx["rows"]
        if r["table"] == table
        for c in r["cells"]
        for i in c["words"]
    ]
    need(bool(positions))
    first, last = min(positions), max(positions)
    need(2 <= first <= 16 and a.native(page, lines[: last + 1]))
    n = preface(lines)
    start = unique(i for i in range(n, first) if SHEET.fullmatch(text(lines[i])))
    year_ids = scope.pipeline.ownership.period(t, paper)
    need(year_ids)
    years, unit, marks = header(lines[start + 1 : first], year_ids)
    need(t["unit"] == text(marks) and set(p.ids(marks)) <= set(t["context_word_ids"]))
    need(
        a.tight([lines[start]])
        and all(
            0 < b[0].y - x[0].y <= 5 * max(x[0].em, b[0].em)
            for x, b in pairwise(lines[start : first + 1])
        )
    )
    for line in lines[first : last + 1]:
        need(not NUMBERED.search(text(line)) and not CHANGE.search(text(line)))
        if scope.pipeline.ownership.scales(text(line)):
            need(flat(line) == flat(marks))
    if flat(lines[start]).startswith("consolidated "):
        need(start == n + 1 and a.tight([lines[n]]))
        need(set(p.ids(lines[n])) <= set(t["context_word_ids"]))
        who = legal(text(lines[n]), True)
        boundary = dict(
            issuer=who, issuer_page=t["page"], issuer_words=p.ids(lines[n]), role="consolidated"
        )
    else:
        boundary = continued(doc, page, lines, n, start, first)
        boundary["role"] = "parent"
        need(len(re.findall(r"[0-9][0-9,.]*", flat(lines[first]))) == len(years))
    return dict(
        **boundary,
        page=t["page"],
        statement_words=p.ids(lines[start]),
        unit_words=p.ids(marks),
        year_words=list(year_ids),
        years=years,
        unit=unit,
        header=a.ids(lines[n:first]),
        source=idx["source_blake3"],
        layout=idx["layout_blake3"],
    )


def lookup(doc, idx, label, *, issuer, role, unit, row_address=None):
    answer = scope.pipeline.lookup(idx, label, row_address=row_address)
    row = answer["row"]
    need(not scope.NONMONEY.search(row["label"]))
    cert = certificate(doc, idx, row["table"])
    need(
        issuer.casefold() == cert["issuer"].casefold()
        and role == cert["role"]
        and unit.casefold() == cert["unit"]
    )
    need(
        row["page"] == cert["page"]
        and len({c["column"] for c in row["cells"]}) == len(row["cells"])
    )
    need(
        all(
            0 <= c["column"] < len(cert["years"]) and c["year"] == cert["years"][c["column"]]
            for c in row["cells"]
        )
    )
    return dict(answer, certificate=cert)
