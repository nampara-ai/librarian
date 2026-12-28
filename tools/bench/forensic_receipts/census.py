"""Account census before financial lookup.

A repeated account can survive a disappearing occurrence. Index unique
source evidence separately from the usable numbers. Resolve a disputed
heading only with a second, complete and independent schedule in the file.
"""

import re
from collections import defaultdict
from copy import deepcopy
from itertools import pairwise
from statistics import median

from forensic_witness import custody

ledger = custody.ledger
annual = ledger.annual_rows
p = custody.physical
PERIOD = re.compile(
    r"\b(years?|months?|periods?|quarters?|fiscal|dates?|ended|ending|as of|historical|history)\b",
    re.I,
)


def key(label):
    return "".join(c for c in ledger.norm(label) if c.isalnum())


def line_of(row, which):
    return {which[i] for cell in row["word_ids"] for i in cell}


def local_annual(table):
    return (
        table["header_page"] == table["page"]
        and len(table["columns"]) >= 2
        and all(ledger.annual(path) for path in table["columns"])
    )


def sheets(doc, report, *, inspect_body=False):
    pages = {q["number"]: q for q in doc["pages"]}
    tables = defaultdict(list)
    for t in report["tables"]:
        tables[t["page"]].append(t)
    for n, batch in tables.items():
        if len(batch) < 2 and not any(
            t["held_word_ids"] or (inspect_body and local_annual(t)) for t in batch
        ):
            continue
        if len(pages[n]["words"]) > p.MAX_WORDS:
            continue
        paper = custody.Paper(pages[n])
        words = {w.i: w for line in paper.lines for w in line}
        yield batch, paper, words


def dispute(first, second, paper):
    """The middle line occupies a data slot. A separate section title breaks the run."""
    if (
        not local_annual(first)
        or not local_annual(second)
        or not first["rows"]
        or not second["rows"]
        or not annual.close(first["positions"], second["positions"])
    ):
        return None
    header = [i for path in second["header_word_ids"] for part in path for i in part]
    if len(header) != len(second["columns"]) or len({paper.which[i] for i in header}) != 1:
        return None
    n = paper.which[header[0]]
    line = paper.lines[n]
    suffix = len(line) - len(header)
    if suffix <= 0 or p.ids(line[suffix:]) != header:
        return None
    stub = line[:suffix]
    label = p.text(stub)
    if not any(c.isalpha() for c in label) or PERIOD.search(label):
        return None
    if line_of(first["rows"][-1], paper.which) != {n - 1} or line_of(
        second["rows"][0], paper.which
    ) != {n + 1}:
        return None
    if any(paper.which[i] >= n - 1 for i in second["context_word_ids"]):
        return None
    return n, stub


def aligned(paper, at, edges):
    """Require five complete native baselines and an uninterrupted body grid."""
    lines = paper.lines
    if at < 2 or at + 2 >= len(lines):
        return False
    band = lines[at - 2 : at + 3]
    if any(paper.words[w.i].get("origin") != "native" for line in band for w in line):
        return False
    if any(not annual.unpack(line, edges) for line in band):
        return False
    labels = [line[0] for line in band]
    em = median(w.em for w in labels)
    if max(w.left for w in labels) - min(w.left for w in labels) > em:
        return False
    if len({paper.words[w.i].get("font") for w in labels}) != 1:
        return False
    gaps = [b.y - a.y for a, b in pairwise(labels)]
    return min(gaps) > 0 and max(gaps) - min(gaps) < em / 2


def recover(table, rows, at, pos, paper, words, twins):
    edges = annual.lanes(table, words)
    if not edges or not aligned(paper, at, edges):
        return None
    if not paper.year_row(table) or not paper.context(table):
        return None
    if not 2 <= pos <= len(rows) - 2:
        return None
    for offset in (-2, -1, 1, 2):
        r = rows[pos + offset - int(offset > 0)]
        if line_of(r, paper.which) != {at + offset}:
            return None
    stub, cells = annual.unpack(paper.lines[at], edges)
    label = p.text(stub)
    if PERIOD.search(label) or not all(value is not None for _, value, _ in cells):
        return None
    names = [ledger.norm(r["label"]) for r in rows]
    names.insert(pos, ledger.norm(label))
    if len(names) != len(set(names)):
        return None
    # Another entity can establish the shape of the schedule. It may never
    # donate numerical amounts, unit, title, or a header to this entity.
    for other in twins:
        if (
            table["columns"] == other["columns"]
            and table["unit"] == other["unit"]
            and names == [ledger.norm(r["label"]) for r in other["rows"]]
            and all(v is not None for v in other["rows"][pos]["values"])
            and any(not p.YEAR.fullmatch(v) for v in other["rows"][pos]["values"])
        ):
            return dict(
                label=label,
                label_word_ids=p.ids(stub),
                prefix="",
                ordinal_word_ids=[],
                bounded=False,
                joined_stub=False,
                values=[v for _, v, _ in cells],
                formats=[f for _, _, f in cells],
                word_ids=[g for g, _, _ in cells],
                corroborating_page=other["page"],
            )
    return None


def revise(doc, report, stats):
    """Reproject simple, independently repeated schedules. Preserve the original report."""
    if report["limits"] or report["withheld"] or len(doc["pages"]) < 2:
        return report
    if any(set(t["review"]) - {"experimental", "unassigned_operand"} for t in report["tables"]):
        return report
    pages = {q["number"]: q for q in doc["pages"]}
    alone = defaultdict(list)
    for t in report["tables"]:
        alone[t["page"]].append(t)
    candidates = [
        t
        for t in report["tables"]
        if local_annual(t) and len(alone[t["page"]]) == 1 and not t["held_word_ids"]
    ]
    if not candidates:
        return report
    ledger.reader.verified(doc, report)
    revised = {}
    for batch, paper, words in sheets(doc, report):
        t = batch[0]
        if not local_annual(t) or not t["rows"]:
            continue
        twins = []
        for other in candidates:
            if other["page"] == t["page"] or other["columns"] != t["columns"]:
                continue
            src = pages[other["page"]]
            if len(src["words"]) > p.MAX_WORDS or any(
                w.get("origin") != "native" for w in src["words"]
            ):
                continue
            check = custody.Paper(src)
            if check.context(other) and check.year_row(other):
                twins.append(other)
        if not twins:
            continue
        if len(batch) == 2 and not any(x["held_word_ids"] for x in batch):
            second = batch[1]
            hit = dispute(t, second, paper)
            if not hit or t["context_word_ids"] != second["context_word_ids"]:
                continue
            at, stub = hit
            rows = t["rows"] + second["rows"]
            pos = len(t["rows"])
            addition = recover(t, rows, at, pos, paper, words, twins)
            if not addition or addition["label_word_ids"] != p.ids(stub):
                continue
            if addition["word_ids"] != [path[0] for path in second["header_word_ids"]]:
                continue
        elif len(batch) == 1 and len(t["held_word_ids"]) == 1:
            held = t["held_word_ids"][0]
            if not held or len({paper.which[i] for i in held}) != 1:
                continue
            at = paper.which[held[0]]
            if p.ids(paper.lines[at]) != held:
                continue
            rows = t["rows"][:]
            pos = sum(max(s) < at for r in rows if (s := line_of(r, paper.which)))
            addition = recover(t, rows, at, pos, paper, words, twins)
            if not addition:
                continue
        else:
            continue
        rows.insert(pos, addition)
        new = deepcopy(t)
        new["rows"] = deepcopy(rows)
        new["review"] = [flag for flag in new["review"] if flag != "unassigned_operand"] + [
            "corroborated_row"
        ]
        new["held_word_ids"] = []
        revised[t["page"]] = [new]
    if not revised:
        return report
    out = ledger.reader.project(
        doc,
        complete_paths=True,
        extract=lambda q: (deepcopy(revised.get(q["number"], alone[q["number"]])), None),
    )
    out.update({k: report[k] for k in ("source_blake3", "layout_blake3", "mode")})
    ledger.reader.verified(doc, out)
    if out["withheld"] or any("disagreement" in t["review"] for t in out["tables"]):
        return report
    stats.update(corroborated_rows=len(revised))
    return out


def gaps(t, paper, words):
    """Find an unowned interior row even when the proposal lost every trace of it."""
    if not local_annual(t) or len(t["rows"]) < 2:
        return
    occupied = {
        i
        for r in t["rows"]
        for g in (r["label_word_ids"], r["ordinal_word_ids"], *r["word_ids"])
        for i in g
    }
    occupied.update(i for g in t["held_word_ids"] for i in g)
    edges = None
    for a, b in pairwise(t["rows"]):
        left, right = line_of(a, paper.which), line_of(b, paper.which)
        if not left or not right or min(right) - max(left) != 2:
            continue
        line = paper.lines[max(left) + 1]
        if occupied.intersection(p.ids(line)):
            continue
        if edges is None:
            edges = annual.lanes(t, words)
            if not edges:
                return
        candidate = annual.unpack(line, edges)
        if not candidate:
            continue
        stub, cells = candidate
        label = p.text(stub)
        if not PERIOD.search(label) and sum(v is not None for _, v, _ in cells) >= 2:
            yield key(label), p.ids(stub)


def audit(doc, report, index, stats):
    """Attach unresolved source locations and mark amounts under a disputed year row."""
    unresolved = defaultdict(list)
    contested = set()
    for batch, paper, words in sheets(doc, report, inspect_body=True):
        for t, u in pairwise(batch):
            hit = dispute(t, u, paper)
            if hit:
                _, stub = hit
                contested.add(u["id"])
                unresolved[key(p.text(stub))].append([u["page"], p.ids(stub)])
        for t in batch:
            for label, ids in gaps(t, paper, words):
                unresolved[label].append([t["page"], ids])
                stats["missing_interior_rows"] += 1
            used = {i for r in t["rows"] for group in r["word_ids"] for i in group}
            for ids in t["held_word_ids"]:
                if not ids or used.intersection(ids):
                    continue
                line = [words[i] for i in ids]
                first = next((j for j, w in enumerate(line) if any(c.isdigit() for c in w.t)), None)
                if not first or sum(any(c.isdigit() for c in w.t) for w in line[first:]) < 2:
                    continue
                name = key(p.text(line[:first]))
                if name:
                    unresolved[name].append([t["page"], ids[:first]])
    if not contested and not unresolved:
        return index
    out = deepcopy(index)
    out["unresolved_accounts"] = dict(unresolved)
    stats.update(disputed_headings=len(contested), unresolved_accounts=len(unresolved))
    for r in out["rows"]:
        if r["table"] in contested:
            for c in r["cells"]:
                if "disputed_heading" not in c["review"]:
                    c["review"].append("disputed_heading")
    return out


def lookup(index, label, *, row_address=None):
    """A withheld occurrence blocks only the unqualified form."""
    if row_address is None and key(label) in index.get("unresolved_accounts", {}):
        raise ValueError("Unresolved account occurrence. Supply a printed row address.")
    return ledger.lookup(index, label, row_address=row_address)
