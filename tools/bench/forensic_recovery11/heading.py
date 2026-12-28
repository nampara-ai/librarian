"""Disputed annual headings and marked negative amounts.

A regular grid alone is inconclusive. Reassign dates only when a printed
total requires exactly these amounts in every lane. A separate hypothesis
can be inspected in experiments. Footnote support retains source indices.
"""

import re
from collections import Counter
from copy import deepcopy
from decimal import Decimal, localcontext
from itertools import pairwise

from blake3 import blake3
from forensic_receipts import census
from forensic_witness import custody

ledger = census.ledger
annual = census.annual
p = census.p
TOTAL = re.compile(r"total\s+\w[\w ,&-]*", re.I)
MONEY = re.compile(
    r"\b(?:expenses?|income|revenues?|costs?|payments?|receipts?|interest|sales|tax(?:es)?|payable|receivable)\b",
    re.I,
)
MARK = re.compile(r"(\([0-9,.]+\))([*†‡])")
UNIT = re.compile(r"\b(?:thousand|million|billion|trillion)s?\b", re.I)


def footing(rows, split):
    """Require an explicit final aggregate, full coverage, and exact additive closure."""
    if not TOTAL.fullmatch(rows[-1]["label"]) or any(
        re.search(r"\b(?:sub)?total\b", row["label"], re.I) for row in rows[:-1]
    ):
        return False
    with localcontext() as ctx:
        ctx.prec = 160
        for col in zip(*(row["values"] for row in rows), strict=True):
            if (
                None in col
                or sum(Decimal(v) for v in col[:-1]) != Decimal(col[-1])
                or sum(Decimal(v) for v in col[split + 1 : -1]) == Decimal(col[-1])
            ):
                return False
    return True


def revise(doc, report, stats, *, hypothesis=False):
    """Reconstruct a single annual grid from its source. Hypothesis is for diagnostics."""
    if (
        report["limits"]
        or report["withheld"]
        or len(doc["pages"]) != 1
        or len(report["tables"]) != 2
    ):
        return report
    first, second = report["tables"]
    if (
        any(t["held_word_ids"] or set(t["review"]) - {"experimental"} for t in (first, second))
        or not UNIT.search(first["unit"])
        or len(UNIT.findall(first["unit"])) != 1
        or any(first[k] != second[k] for k in ("title", "unit", "context_word_ids"))
        or len(first["columns"]) < 3
        or any(w.get("reread") for w in doc["pages"][0]["words"])
        or len(doc["pages"][0]["words"]) > p.MAX_WORDS
    ):
        return report
    paper = custody.Paper(doc["pages"][0])
    hit = census.dispute(first, second, paper)
    if (
        not hit
        or not paper.context(first)
        or not paper.year_row(first)
        or not paper.year_row(second)
    ):
        return report
    at, stub = hit
    if not MONEY.search(p.text(stub)):
        return report
    words = {w.i: w for line in paper.lines for w in line}
    edges = annual.lanes(first, words)
    if not edges or not census.aligned(paper, at, edges):
        return report
    years = ledger.dates(first, paper.page)[0]
    values = ledger.dates(second, paper.page)[0]
    if not years or not values or len({int(b) - int(a) for a, b in pairwise(years)}) != 1:
        return report
    if len({int(b) - int(a) for a, b in pairwise(values)}) == 1:
        return report
    label, cells = annual.unpack(paper.lines[at], edges)
    if (
        label != stub
        or [g for g, _, _ in cells] != [path[0] for path in second["header_word_ids"]]
        or tuple(v for _, v, _ in cells) != values
    ):
        return report
    ledger.reader.verified(doc, report)
    addition = dict(
        label=p.text(stub),
        label_word_ids=p.ids(stub),
        word_ids=[g for g, _, _ in cells],
        values=list(values),
        formats=[s for _, _, s in cells],
        prefix="",
        ordinal_word_ids=[],
        bounded=False,
        joined_stub=False,
    )
    rows = first["rows"] + [addition] + second["rows"]
    if len({census.key(r["label"]) for r in rows}) != len(rows):
        return report
    # Every included observation must occupy a single complete physical row.
    for n, r in enumerate(rows, start=at - len(first["rows"])):
        if n < 0 or n >= len(paper.lines):
            return report
        line = paper.lines[n]
        if any(paper.words[w.i].get("origin") != "native" for w in line):
            return report
        unpacked = annual.unpack(line, edges)
        if (
            not unpacked
            or p.ids(unpacked[0]) != r["label_word_ids"]
            or [g for g, _, _ in unpacked[1]] != r["word_ids"]
        ):
            return report
    proved = footing(rows, len(first["rows"]))
    if not proved and not hypothesis:
        stats["unproved_period_split"] += 1
        return report
    kind = "aggregate_verified_period_split" if proved else "unproved_period_hypothesis"
    table = deepcopy(dict(first, rows=rows))
    table["review"].append(kind)
    out = ledger.reader.project(doc, complete_paths=True, extract=lambda page: ([table], None))
    out.update({k: report[k] for k in ("mode", "source_blake3", "layout_blake3")})
    if out["withheld"] or "disagreement" in table["review"]:
        return report
    ledger.reader.verified(doc, out)
    stats[kind] += 1
    return out


def markers(page, held):
    """Require a unique attached mark plus a unique native footnote below the grid."""
    if (
        not held
        or len(page["words"]) > p.MAX_WORDS
        or any(type(i) is not int or not 0 <= i < len(page["words"]) for i in held)
    ):
        return None
    words = page["words"]
    marked = [(i, m) for i in held if (m := MARK.fullmatch(words[i]["text"]))]
    if len(marked) != 1:
        return None
    i, match = marked[0]
    literal, mark = match.groups()
    if (
        not p.parse(literal)
        or sum(w["text"].count(mark) for w in words) != 2
        or any(w.get("origin") != "native" for w in words)
    ):
        return None
    paper = custody.Paper(page)
    note = paper.lines[-1]
    if (
        p.ids(paper.lines[paper.which[i]]) != held
        or paper.which[i] + 2 >= len(paper.lines)
        or len(note) < 3
        or note[0].t != mark
        or not any(w.t.isalpha() for w in note[1:])
        or any(words[w.i].get("origin") != "native" for w in note)
        or any(ch.isdigit() for w in note for ch in w.t)
        or p.SCALE.search(p.text(note))
        or re.search(
            r"\b(?:instead|exclude|incorrect|error|unaudited|preliminary|restated|reversed|omit|restate|except)\b",
            p.text(note),
            re.I,
        )
        or any(w.get("reread") for w in words)
    ):
        return None
    return dict(
        page=page["number"],
        index=i,
        raw=words[i]["text"],
        numeric=literal,
        marker=mark,
        note=p.ids(note),
        held=list(held),
    )


def note_view(doc, report):
    """Make a local, one-word verification view. Original layout stays immutable."""
    if report["limits"] or report["withheld"] or len(doc["pages"]) < 2 or len(report["tables"]) < 2:
        return None
    held = [(t["page"], g) for t in report["tables"] for g in t["held_word_ids"]]
    if len(held) != 1:
        return None
    n, ids = held[0]
    page = next(q for q in doc["pages"] if q["number"] == n)
    proof = markers(page, ids)
    if not proof:
        return None
    if any(set(t["review"]) - {"experimental", "unassigned_operand"} for t in report["tables"]):
        return None
    if sum(len(q["words"]) for q in doc["pages"]) > p.MAX_WORDS:
        return None
    ledger.reader.verified(doc, report)
    i = proof["index"]
    words = list(page["words"])
    words[i] = dict(words[i], text=proof["numeric"])
    pages = [dict(q, words=words) if q is page else q for q in doc["pages"]]
    copy = dict(doc, pages=pages)
    h = blake3(ledger.wire(copy)).hexdigest()
    base = dict(report, layout_blake3=h)
    candidate = census.revise(copy, base, Counter())
    if candidate is base:
        return None
    return copy, candidate, h, proof


def select(doc, report, h, stats, downstream):
    """Run the ordinary selection first. Accept one independently corroborated added row."""
    chosen = revise(doc, report, stats)
    baseline_stats = Counter()
    base, used = downstream(doc, chosen, h, baseline_stats)
    stats.update(baseline_stats)
    if used or chosen is not report:
        return base, used
    view = note_view(doc, report)
    if not view:
        return base, used
    copy, rep, derived, proof = view
    recovered_stats = Counter()
    candidate, selected = downstream(copy, rep, derived, recovered_stats)
    if selected or base["tables"].keys() != candidate["tables"].keys():
        return base, used

    def evidence(idx):
        return {r["address"]: (r["table"], r["label"], r["cells"]) for r in idx["rows"]}

    original = evidence(base)
    current = evidence(candidate)
    extra = current.keys() - original.keys()
    if (
        len(extra) != 1
        or len(current) != len(candidate["rows"])
        or len(original) != len(base["rows"])
        or not all(current.get(k) == v for k, v in original.items())
    ):
        return base, used
    row = next(r for r in candidate["rows"] if r["address"] in extra)
    if (
        row["page"] != proof["page"]
        or any(c["review"] for c in row["cells"])
        or sorted(row["label_words"] + [i for c in row["cells"] for i in c["words"]])
        != sorted(proof["held"])
    ):
        return base, used
    for key, t in base["tables"].items():
        meta = candidate["tables"][key]
        if any(t[k] != meta.get(k) for k in t if k != "review") or set(t["review"]) - set(
            meta["review"]
        ) - {"unassigned_operand"}:
            return base, used
    old = base.get("unresolved_accounts", {})
    new = candidate.get("unresolved_accounts", {})
    if any(
        not all(a in new.get(label, []) for a in locations)
        for label, locations in old.items()
        if label != census.key(row["label"])
    ):
        return base, used
    proof.update(
        original_layout=h,
        derived_layout=derived,
        original_projection=ledger.digest(report),
        derived_projection=ledger.digest(rep),
        address=row["address"],
    )
    meta = candidate["tables"][row["table"]]
    meta["footnote_evidence"] = proof
    candidate["layout_blake3"] = h
    stats.subtract(baseline_stats)
    stats.update(recovered_stats)
    stats["confirmed_note_row"] += 1
    return candidate, selected
