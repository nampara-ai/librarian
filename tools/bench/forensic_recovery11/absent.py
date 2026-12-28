"""Index printed account locations that have no surviving numeric record.

A location can challenge uniqueness. It cannot supply a value, owner or date.
No dependency on prior table proposals, previous indices or answer manifests.
"""

import re
from collections import defaultdict
from itertools import pairwise
from statistics import median

from forensic_receipts import pipeline

cash = pipeline.cash
census = pipeline.census
p = cash.p
ledger = pipeline.ledger
DATE = re.compile(r"\b(?:years? ended|periods? ended|as of|fiscal year|quarter ended)\b", re.I)
YEAR = re.compile(r"[12]\d{3}")


def ownership(rows):
    return {
        i
        for r in rows
        for g in [r["label_words"], r["ordinal_words"], *(c["words"] for c in r["cells"])]
        for i in g
    }


def edges_for(table, rows, paper, words):
    xs = pipeline.omissions.headings(table, paper.page)
    if not 2 <= len(xs) <= 8:
        return None
    step = min(b - a for a, b in pairwise(xs))
    if step <= 0:
        return None
    ends = [[] for _ in xs]
    for r in rows:
        for cell in r["cells"]:
            core = [
                words[i]
                for i in cell["words"]
                if i in words and any(s.isdigit() for s in words[i].t)
            ]
            if len(core) == 1:
                ends[cell["column"]].append(core[0])
    if min(map(len, ends)) == 0:
        return None
    edges = [median(w.r for w in group) for group in ends]
    em = median(w.em for group in ends for w in group)
    if min(b - a for a, b in pairwise(edges)) < 3 * em or any(
        abs(x - median(w.x for w in group)) > step / 2 for x, group in zip(xs, ends, strict=True)
    ):
        return None
    return edges


LINKS = frozenset("and or of to for from the in including at with".split())


def adjacent(words, anchor, left, margin, prior, claimed):
    if not words or words[-1].r >= margin or words[-1].t.endswith(":"):
        return False
    if any(w.i in claimed or prior.words[w.i].get("origin") != "native" for w in words):
        return False
    dist = abs(anchor.y - words[0].y)
    return (
        0 < dist <= 2 * max(anchor.em, words[0].em)
        and abs(left - words[0].left) <= 2 * max(anchor.em, words[0].em)
        and any(c.isalpha() for w in words for c in w.t)
    )


def stub_at(n, stub, paper, edges, claimed):
    # Reconstruct one printed break. Reject free section labels and loose text.
    pitch = min(b - a for a, b in pairwise(edges))
    margin = edges[0] - pitch / 2
    line = paper.lines[n]
    prior = paper.lines[n - 1] if n else []
    following = paper.lines[n + 1] if n + 1 < len(paper.lines) else []
    if not stub:
        if prior and adjacent(prior, line[0], prior[0].left, margin, paper, claimed):
            return prior
        return []
    if prior and adjacent(prior, stub[0], stub[0].left, margin, paper, claimed):
        hanging = prior[-1].r >= margin - pitch and (
            prior[-1].t.lower() in LINKS or stub[0].t.isupper()
        )
        capitals = len(stub) == 1 and stub[0].t.isupper() and prior[0].t.isupper()
        linked = stub[0].t[:1].islower() or stub[0].t.startswith(".")
        if (
            (linked or hanging or capitals)
            and not prior[-1].t.endswith(".")
            and not DATE.search(p.text(prior))
        ):
            return prior + stub
    if following and adjacent(following, stub[0], stub[0].left, margin, paper, claimed):
        if stub[-1].t.lower() in LINKS and following[0].t[:1].islower():
            return stub + following
    return stub


def locate(table, rows, paper, words, claimed, stop):
    if not rows or not census.local_annual(table):
        return
    edges = edges_for(table, rows, paper, words)
    if not edges:
        return
    header = [paper.which[i] for col in table["header_word_ids"] for g in col for i in g]
    if not header:
        return
    anchors = {paper.which[i] for row in rows for c in row["cells"] for i in c["words"]}
    for n in range(max(header) + 1, stop):
        line = paper.lines[n]
        if not line or any(
            w.i in claimed or paper.words[w.i].get("origin") != "native" for w in line
        ):
            continue
        split = cash.parts(line, edges)
        if not split:
            continue
        stub, cells = split
        marked = [group for group, _, _ in cells if group]
        if len(marked) < 2 and not (n - 1 in anchors and n + 1 in anchors):
            continue
        # An amount alongside printed dashes is evidence of a row. A dash
        # remains unvalued. An independent year run can open a new schedule.
        if all(len(g) == 1 and YEAR.fullmatch(words[g[0]].t) for g in marked):
            values = [int(words[g[0]].t) for g in marked]
            if len(set(values)) == len(values) and len({x < y for x, y in pairwise(values)}) == 1:
                continue
        label = stub_at(n, stub, paper, edges, claimed)
        name = p.text(label)
        if not any(c.isalpha() for c in name) or DATE.search(name):
            continue
        yield census.key(name), p.ids(label), marked


def scan(paper, rows, tables):
    """Localize unassigned lines using the remaining records on one page."""
    by_table = defaultdict(list)
    for r in rows:
        by_table[r["table"]].append(r)
    claimed = ownership(rows)
    words = {w.i: w for line in paper.lines for w in line}
    starts = {}
    for key in by_table:
        meta = tables[key]
        if not census.local_annual(meta):
            continue
        line_ids = [paper.which[i] for col in meta["header_word_ids"] for g in col for i in g]
        if line_ids:
            starts[key] = min(line_ids)
    for key, start in starts.items():
        stop = min((v for v in starts.values() if v > start), default=len(paper.lines))
        yield from locate(tables[key], by_table[key], paper, words, claimed, stop)


def audit(doc, idx, stats):
    if not idx["rows"]:
        return idx
    by_page = defaultdict(list)
    for r in idx["rows"]:
        by_page[r["page"]].append(r)
    disputed = {k: list(v) for k, v in idx.get("unresolved_accounts", {}).items()}
    seen = set()
    additions = []
    for pg in doc["pages"]:
        number = pg["number"]
        if number not in by_page or len(pg["words"]) > p.MAX_WORDS:
            continue
        for name, ids, marks in scan(cash.custody.Paper(pg), by_page[number], idx["tables"]):
            if (number, tuple(ids)) in seen:
                continue
            seen.add((number, tuple(ids)))
            location = [number, ids]
            if location not in disputed.setdefault(name, []):
                disputed[name].append(location)
            additions.append(dict(page=number, label_words=ids, groups=marks))
    if not additions:
        return idx
    stats["unassigned_rows"] += len(additions)
    return dict(idx, unresolved_accounts=disputed, unassigned_rows=additions)
